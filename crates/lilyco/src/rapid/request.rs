use axum::{
    body::{to_bytes, Body},
    http::{header::CONTENT_TYPE, HeaderMap, Method, Request, StatusCode},
    Router,
};
use lilyco_core::{safety::SafetyTier, AppError};
use percent_encoding::{utf8_percent_encode, NON_ALPHANUMERIC};
use serde_json::Value;
use tokio::runtime::Handle;
use tower::ServiceExt;

use super::INPUT;

type Validate = fn(&Value) -> Result<(), AppError>;

#[derive(Clone, Copy)]
pub(super) enum Transport {
    Get,
    Query(Validate),
    Path(Validate),
    Json,
}

impl Transport {
    pub(super) fn method(self) -> Method {
        match self {
            Self::Json => Method::POST,
            _ => Method::GET,
        }
    }

    pub(super) fn default_safety(self) -> SafetyTier {
        match self {
            Self::Json => SafetyTier::Confirm,
            _ => SafetyTier::ReadOnly,
        }
    }

    pub(super) fn request(self, path: &str, args: &Value) -> Result<Request<Body>, AppError> {
        let target = match self {
            Self::Query(validate) => query_target(path, &parse_input(args, validate)?)?,
            Self::Path(validate) => path_target(path, &parse_input(args, validate)?)?,
            _ => path.to_owned(),
        };
        let request = Request::builder().uri(target).method(self.method());
        let request = if matches!(self, Self::Json) {
            let input = input_text(args)?;
            request
                .header(CONTENT_TYPE, "application/json")
                .body(Body::from(input.to_owned()))
        } else {
            request.body(Body::empty())
        };
        request.map_err(|error| AppError::InvalidArg(error.to_string()))
    }
}

fn input_text(args: &Value) -> Result<&str, AppError> {
    args.as_object()
        .filter(|object| object.len() == 1)
        .and_then(|object| object.get(INPUT))
        .and_then(Value::as_str)
        .ok_or_else(|| {
            AppError::InvalidArg("Expected a single argument named input with JSON text".into())
        })
}

fn parse_input(args: &Value, validate: Validate) -> Result<Value, AppError> {
    let value = serde_json::from_str(input_text(args)?)
        .map_err(|error| AppError::InvalidArg(format!("Invalid JSON input: {error}")))?;
    validate(&value)?;
    Ok(value)
}

fn query_target(path: &str, value: &Value) -> Result<String, AppError> {
    let object = value
        .as_object()
        .ok_or_else(|| AppError::InvalidArg("Query parameters must be a JSON object".into()))?;
    let pairs = object
        .iter()
        .filter(|(_, value)| !value.is_null())
        .map(|(name, value)| scalar(value).map(|value| (name, value)))
        .collect::<Result<Vec<_>, _>>()?;
    let query = serde_urlencoded::to_string(pairs)
        .map_err(|error| AppError::InvalidArg(error.to_string()))?;
    if query.is_empty() {
        return Ok(path.to_owned());
    }
    Ok(format!("{path}?{query}"))
}

fn path_target(path: &str, value: &Value) -> Result<String, AppError> {
    let object = value
        .as_object()
        .ok_or_else(|| AppError::InvalidArg("Path parameters must be a JSON object".into()))?;
    let mut count = 0;
    let mut target = String::new();
    for segment in path.trim_start_matches('/').split('/') {
        target.push('/');
        let Some(name) = segment.strip_prefix('{').and_then(|s| s.strip_suffix('}')) else {
            target.push_str(segment);
            continue;
        };
        count += 1;
        let value = object
            .get(name)
            .ok_or_else(|| AppError::InvalidArg(format!("Missing path parameter {name}")))?;
        let value = scalar(value)?;
        if value.is_empty() {
            return Err(AppError::InvalidArg(format!("Empty path parameter {name}")));
        }
        target.extend(utf8_percent_encode(&value, NON_ALPHANUMERIC));
    }
    if count != object.len() {
        return Err(AppError::InvalidArg("Unexpected path parameters".into()));
    }
    Ok(target)
}

fn scalar(value: &Value) -> Result<String, AppError> {
    match value {
        Value::String(value) => Ok(value.clone()),
        Value::Bool(value) => Ok(value.to_string()),
        Value::Number(value) => Ok(value.to_string()),
        _ => Err(AppError::InvalidArg(
            "HTTP parameters must be strings, numbers or booleans".into(),
        )),
    }
}

#[derive(Clone)]
pub(super) struct Dispatch {
    pub(super) router: Router,
    pub(super) headers: HeaderMap,
    runtime: Handle,
}

impl Dispatch {
    pub(super) fn new(router: Router, runtime: Handle) -> Self {
        Self {
            router,
            headers: HeaderMap::new(),
            runtime,
        }
    }

    pub(super) fn call(&self, mut request: Request<Body>) -> Result<Value, AppError> {
        // Lilyco runs handlers on its executor thread. Reject direct calls from
        // Tokio tasks where blocking the runtime would panic.
        if Handle::try_current().is_ok() {
            return Err(AppError::Runtime(
                "Run Rapid commands through the Lilyco executor".into(),
            ));
        }
        let content_type = request.headers().get(CONTENT_TYPE).cloned();
        request.headers_mut().extend(self.headers.clone());
        if let Some(content_type) = content_type {
            request.headers_mut().insert(CONTENT_TYPE, content_type);
        }
        let router = self.router.clone();
        // The spawned task also reports runtime shutdown as a join error.
        let call = self.runtime.spawn(async move {
            let response = match router.oneshot(request).await {
                Ok(response) => response,
                Err(never) => match never {},
            };
            let status = response.status();
            let body = to_bytes(response.into_body(), usize::MAX)
                .await
                .map_err(|error| AppError::Runtime(error.to_string()))?;
            if status.is_success() {
                return Ok(serde_json::from_slice(&body)?);
            }
            Err(response_error(status, &body))
        });
        self.runtime
            .block_on(call)
            .map_err(|error| AppError::Runtime(error.to_string()))?
    }
}

fn response_error(status: StatusCode, body: &[u8]) -> AppError {
    let problem = serde_json::from_slice::<Value>(body).ok();
    let code = problem
        .as_ref()
        .and_then(|value| value.get("code"))
        .and_then(Value::as_str);
    let message = match code {
        Some(code) => format!("Rapid returned {status} ({code})"),
        None => format!("Rapid returned {status}"),
    };
    match status {
        StatusCode::UNAUTHORIZED | StatusCode::FORBIDDEN => AppError::Safety(message),
        _ if status.is_client_error() => AppError::InvalidInput(message),
        _ => AppError::Runtime(message),
    }
}
