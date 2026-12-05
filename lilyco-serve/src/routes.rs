use std::collections::{BTreeMap, HashMap};
use std::convert::Infallible;
use std::path::PathBuf;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

use axum::extract::rejection::JsonRejection;
use axum::extract::{DefaultBodyLimit, Path, State};
use axum::http::{header, HeaderMap, HeaderValue};
use axum::response::sse::{Event, KeepAlive, Sse};
use axum::response::{Html, IntoResponse, Response};
use axum::routing::{get, post};
use axum::{Extension, Json, Router};
use lilyco_core::executor;
use lilyco_core::progress::Progress;
use lilyco_core::registry::{RegisteredCommand, Registry};
use lilyco_core::safety::SafetyTier;
use lilyco_core::{view::Component, CommandSchema};
use serde::Serialize;
use serde_json::{json, Value};
use tower_http::cors::{AllowOrigin, Any, CorsLayer};
use tower_http::services::{ServeDir, ServeFile};

use crate::config::ServeConfig;
use crate::error::ApiError;
use crate::jobs::{self, JobOptions, JobStore};
use crate::openapi::{build_agent_card, build_llms_txt, build_openapi_for, OpenApiOptions};

/// 轻量固定窗口限流器（零重依赖，Rule of 4: 3 fields）
pub struct RateLimiter {
    limit_per_sec: u32,
    state: Mutex<(Instant, u32)>,
}

impl RateLimiter {
    pub fn new(limit_per_sec: u32) -> Self {
        Self {
            limit_per_sec,
            state: Mutex::new((Instant::now(), 0)),
        }
    }

    pub fn allow(&self) -> bool {
        let Ok(mut guard) = self.state.lock() else {
            return true;
        };
        let now = Instant::now();
        if now.duration_since(guard.0) >= Duration::from_secs(1) {
            *guard = (now, 1);
            return true;
        }
        if guard.1 < self.limit_per_sec {
            guard.1 += 1;
            true
        } else {
            false
        }
    }

    pub fn limit(&self) -> u32 {
        self.limit_per_sec
    }
}

/// 共享服务状态（Rule of 4: 4 fields）
pub struct ServeState {
    pub config: ServeConfig,
    pub registry: Registry,
    pub output_schemas: HashMap<String, Value>,
    pub limiter: Option<RateLimiter>,
}

#[derive(Debug, Serialize)]
struct TelemetryPoint {
    key: String,
    value: Value,
}

#[derive(Debug, Serialize)]
struct CommandOk {
    ok: bool,
    command: String,
    data: Value,
    telemetry: Vec<TelemetryPoint>,
    #[serde(skip_serializing_if = "BTreeMap::is_empty")]
    views: BTreeMap<String, Component>,
    elapsed_ms: u64,
}

/// 构建无头 Axum REST + SSE + OpenAPI 3.1 路由（带 `/docs`、限流、Body 上限、CORS 与可选静态 SPA 目录）
pub fn build_router(state: Arc<ServeState>) -> Router {
    build_router_with(
        state,
        jobs::new_store(JobOptions::default()),
        DirectCommands::default(),
    )
}

#[derive(Clone, Copy)]
pub(crate) struct DirectCommands {
    pub enabled: bool,
    pub strict: bool,
}

impl Default for DirectCommands {
    fn default() -> Self {
        Self {
            enabled: true,
            strict: false,
        }
    }
}

pub(crate) fn build_router_with(
    state: Arc<ServeState>,
    jobs: JobStore,
    direct: DirectCommands,
) -> Router {
    let cors = build_cors_layer(&state.config.security.cors_origins);
    let max_body = state.config.security.max_body_bytes;
    let static_dir = state.config.network.static_dir.clone();

    let mut router = Router::new()
        .route("/health", get(health_handler))
        .route("/docs", get(docs_handler))
        .route("/openapi.json", get(openapi_handler))
        .route("/llms.txt", get(llms_txt_handler))
        .route("/.well-known/agent.json", get(agent_card_handler))
        .route("/api/v1/commands", get(list_commands_handler));
    if direct.enabled {
        router = router
            .route("/api/v1/{cmd}", post(invoke_command_handler))
            .route("/api/v1/{cmd}/stream", post(stream_command_handler));
    }
    let mut router = jobs::attach(router, jobs)
        .layer(Extension(direct))
        .layer(DefaultBodyLimit::max(max_body))
        .layer(cors)
        .with_state(state);

    if let Some(dir) = static_dir {
        router = attach_static_spa(router, dir);
    }
    router
}

fn attach_static_spa(router: Router, dir: PathBuf) -> Router {
    let index = dir.join("index.html");
    let service = ServeDir::new(dir).fallback(ServeFile::new(index));
    router.fallback_service(service)
}

fn build_cors_layer(origins: &[String]) -> CorsLayer {
    let base = CorsLayer::new()
        .allow_methods(Any)
        .allow_headers(Any)
        .expose_headers([header::LOCATION, header::CONTENT_DISPOSITION]);
    if origins.is_empty() {
        return base.allow_origin(Any);
    }
    let parsed: Vec<HeaderValue> = origins
        .iter()
        .filter_map(|o| HeaderValue::from_str(o.trim()).ok())
        .filter(|origin| origin != "*")
        .collect();
    base.allow_origin(AllowOrigin::list(parsed))
}

async fn health_handler(State(state): State<Arc<ServeState>>) -> Json<Value> {
    Json(json!({
        "ok": true,
        "service": state.config.service_name,
        "version": state.config.version,
        "mode": "headless-openapi"
    }))
}

/// 极薄 Scalar OpenAPI 3.1 交互文档入口（媲美 FastAPI `/docs`，零业务 UI 耦合）
async fn docs_handler(State(state): State<Arc<ServeState>>) -> Html<String> {
    let title = state
        .config
        .service_name
        .replace('&', "&amp;")
        .replace('<', "&lt;")
        .replace('>', "&gt;");
    Html(format!(
        r#"<!doctype html>
<html lang="en">
<head>
  <meta charset="utf-8" />
  <meta name="viewport" content="width=device-width, initial-scale=1" />
  <title>{title} · OpenAPI Docs</title>
</head>
<body>
  <script id="api-reference" data-url="/openapi.json"></script>
  <script src="https://cdn.jsdelivr.net/npm/@scalar/api-reference"></script>
</body>
</html>"#
    ))
}

async fn openapi_handler(
    State(state): State<Arc<ServeState>>,
    Extension(direct): Extension<DirectCommands>,
) -> Json<Value> {
    Json(build_openapi_for(
        &state.config.service_name,
        &state.config.version,
        &state.registry,
        OpenApiOptions {
            output_schemas: &state.output_schemas,
            direct,
            authenticated: state.config.security.auth_token.is_some(),
        },
    ))
}

async fn llms_txt_handler(
    State(state): State<Arc<ServeState>>,
    Extension(direct): Extension<DirectCommands>,
) -> Response {
    (
        [(header::CONTENT_TYPE, "text/plain; charset=utf-8")],
        build_llms_txt(&state.config.service_name, &state.registry, direct.enabled),
    )
        .into_response()
}

async fn agent_card_handler(
    State(state): State<Arc<ServeState>>,
    Extension(direct): Extension<DirectCommands>,
) -> Json<Value> {
    Json(build_agent_card(
        &state.config.service_name,
        &state.config.version,
        &state.registry,
        direct.enabled,
    ))
}

async fn list_commands_handler(
    State(state): State<Arc<ServeState>>,
    Extension(direct): Extension<DirectCommands>,
) -> Json<Value> {
    let commands: Vec<Value> = state
        .registry
        .visible()
        .map(|c| {
            let mut command = json!({
                "name": c.schema.name,
                "about": c.schema.about,
                "aliases": c.aliases,
                "safety": format!("{:?}", c.schema.safety),
                "job_endpoint": "/api/v1/managed/jobs",
                "schema": c.schema.to_json_schema(),
                "output_schema": state.output_schemas.get(&c.schema.name)
            });
            if direct.enabled {
                command["endpoint"] = json!(format!("/api/v1/{}", c.schema.name));
                command["stream_endpoint"] = json!(format!("/api/v1/{}/stream", c.schema.name));
            }
            command
        })
        .collect();
    Json(json!({ "ok": true, "commands": commands }))
}

pub(crate) fn check_access(state: &ServeState, headers: &HeaderMap) -> Result<(), Box<Response>> {
    if let Some(limiter) = &state.limiter {
        if !limiter.allow() {
            return Err(Box::new(ApiError::rate_limited(limiter.limit())));
        }
    }
    if let Some(expected) = state.config.security.auth_token.as_deref() {
        if !matches_bearer(headers, expected) {
            return Err(Box::new(ApiError::unauthorized(
                "missing or invalid bearer token",
            )));
        }
    }
    Ok(())
}

pub(crate) fn find_command<'a>(
    state: &'a ServeState,
    headers: &HeaderMap,
    cmd_name: &str,
) -> Result<&'a RegisteredCommand, Box<Response>> {
    let Some(cmd) = state.registry.get(cmd_name) else {
        return Err(Box::new(ApiError::not_found(cmd_name)));
    };
    if cmd.hidden {
        return Err(Box::new(ApiError::not_found(cmd_name)));
    }
    if let Some(denied) = enforce_safety(
        cmd.schema.safety,
        headers,
        state.config.security.auth_token.as_deref(),
    ) {
        return Err(Box::new(denied));
    }
    Ok(cmd)
}

pub(crate) fn validate_arguments(
    schema: &CommandSchema,
    args: &Value,
    strict: bool,
) -> Result<(), Box<Response>> {
    let Some(object) = args.as_object() else {
        return Err(Box::new(ApiError::validation(
            "Command arguments must be a JSON object".into(),
        )));
    };
    if strict {
        if let Some(unexpected) = object
            .keys()
            .find(|key| !schema.args.iter().any(|arg| &arg.name == *key))
        {
            return Err(Box::new(ApiError::validation(format!(
                "Unknown command argument: {unexpected}"
            ))));
        }
    }
    if let Err(err) = schema.validate_args(args) {
        return Err(Box::new(ApiError::validation(err.to_string())));
    }
    Ok(())
}

fn preflight_command<'a>(
    request: &'a ServeState,
    headers: &HeaderMap,
    cmd_name: &str,
    input: (&Value, bool),
) -> Result<&'a RegisteredCommand, Box<Response>> {
    check_access(request, headers)?;
    let cmd = find_command(request, headers, cmd_name)?;
    validate_arguments(&cmd.schema, input.0, input.1)?;
    Ok(cmd)
}

async fn invoke_command_handler(
    State(state): State<Arc<ServeState>>,
    Extension(direct): Extension<DirectCommands>,
    headers: HeaderMap,
    Path(cmd_name): Path<String>,
    body: Result<Option<Json<Value>>, JsonRejection>,
) -> Response {
    let started = Instant::now();
    let args = match body {
        Ok(body) => body.map_or_else(|| json!({}), |Json(value)| value),
        Err(error) => return ApiError::json_rejection(error),
    };
    let cmd = match preflight_command(&state, &headers, &cmd_name, (&args, direct.strict)) {
        Ok(c) => c,
        Err(resp) => return *resp,
    };

    let Some(handler) = cmd.handler.clone() else {
        return ApiError::runtime(format!("command `{cmd_name}` has no registered handler"));
    };

    let outcome = match tokio::task::spawn_blocking(move || executor::execute(handler, args)).await
    {
        Ok(out) => out,
        Err(err) => return ApiError::runtime(format!("executor join error: {err}")),
    };

    let telemetry: Vec<TelemetryPoint> = outcome
        .events
        .iter()
        .filter_map(|ev| match ev {
            Progress::Telemetry { key, value } => Some(TelemetryPoint {
                key: key.clone(),
                value: value.clone(),
            }),
            _ => None,
        })
        .collect();

    let views = outcome
        .events
        .into_iter()
        .filter_map(|event| match event {
            Progress::View {
                id,
                component: component @ Component::OpenUi { .. },
            } => Some((id, component)),
            _ => None,
        })
        .collect();

    let elapsed_ms = started.elapsed().as_millis() as u64;
    match outcome.result {
        Ok(data) => {
            eprintln!("[lilyco-serve] POST /api/v1/{cmd_name} status=200 elapsed_ms={elapsed_ms}");
            Json(CommandOk {
                ok: true,
                command: cmd.schema.name.clone(),
                data,
                telemetry,
                views,
                elapsed_ms,
            })
            .into_response()
        }
        Err(err) => {
            eprintln!(
                "[lilyco-serve] POST /api/v1/{cmd_name} status=500 elapsed_ms={elapsed_ms} err={err}"
            );
            ApiError::runtime(err.to_string())
        }
    }
}

/// SSE 流式执行端点：实时推送 `started / tick / log / telemetry / view / done / error` 事件
async fn stream_command_handler(
    State(state): State<Arc<ServeState>>,
    Extension(direct): Extension<DirectCommands>,
    headers: HeaderMap,
    Path(cmd_name): Path<String>,
    body: Result<Option<Json<Value>>, JsonRejection>,
) -> Response {
    let args = match body {
        Ok(body) => body.map_or_else(|| json!({}), |Json(value)| value),
        Err(error) => return ApiError::json_rejection(error),
    };
    let cmd = match preflight_command(&state, &headers, &cmd_name, (&args, direct.strict)) {
        Ok(c) => c,
        Err(resp) => return *resp,
    };
    let Some(handler) = cmd.handler.clone() else {
        return ApiError::runtime(format!("command `{cmd_name}` has no registered handler"));
    };

    let task = executor::spawn(handler, args);
    let cancel = CancelOnDisconnect(Some(task.cancel.clone()));
    let (tx, mut rx) = tokio::sync::mpsc::channel::<Progress>(32);
    tokio::task::spawn_blocking(move || {
        for ev in task.rx {
            let terminal = matches!(ev, Progress::Done { .. } | Progress::Error { .. });
            if tx.blocking_send(ev).is_err() || terminal {
                break;
            }
        }
        let _ = task.handle.join();
    });

    let stream = async_stream::stream! {
        let mut cancel = cancel;
        while let Some(progress) = rx.recv().await {
            if matches!(progress, Progress::Done { .. } | Progress::Error { .. }) {
                cancel.0 = None;
            }
            if let Ok(event) = Event::default().event(progress_event_name(&progress)).json_data(&progress) {
                yield Ok::<Event, Infallible>(event);
            }
        }
    };

    Sse::new(stream)
        .keep_alive(KeepAlive::default())
        .into_response()
}

struct CancelOnDisconnect(Option<Arc<AtomicBool>>);

impl Drop for CancelOnDisconnect {
    fn drop(&mut self) {
        if let Some(cancel) = &self.0 {
            cancel.store(true, Ordering::Relaxed);
        }
    }
}

fn progress_event_name(ev: &Progress) -> &'static str {
    match ev {
        Progress::Started { .. } => "started",
        Progress::Tick { .. } => "tick",
        Progress::Log { .. } => "log",
        Progress::Telemetry { .. } => "telemetry",
        Progress::Done { .. } => "done",
        Progress::Error { .. } => "error",
        _ => "event",
    }
}

fn enforce_safety(
    tier: SafetyTier,
    headers: &HeaderMap,
    configured_token: Option<&str>,
) -> Option<Response> {
    match tier {
        SafetyTier::ReadOnly => None,
        SafetyTier::Confirm => {
            let confirmed = headers
                .get("x-lilyco-confirm")
                .and_then(|v| v.to_str().ok())
                .is_some_and(|v| v.eq_ignore_ascii_case("true") || v == "1");
            if confirmed {
                None
            } else {
                Some(ApiError::safety_denied(
                    "E_SAFETY_CONFIRM",
                    "T1 command requires explicit confirmation",
                    "Send header `X-Lilyco-Confirm: true` after human approval",
                ))
            }
        }
        SafetyTier::Token => {
            let ok = configured_token.is_some_and(|expected| matches_bearer(headers, expected));
            if ok {
                None
            } else {
                Some(ApiError::safety_denied(
                    "E_SAFETY_TOKEN",
                    "T2 command requires capability bearer token",
                    "Configure an authentication token and send it as a Bearer token",
                ))
            }
        }
        SafetyTier::NeverAuto => Some(ApiError::safety_denied(
            "E_SAFETY_FORBIDDEN",
            "T3 command is forbidden over HTTP API",
            "This operation cannot be invoked remotely",
        )),
    }
}

fn extract_bearer(headers: &HeaderMap) -> Option<&str> {
    headers
        .get(header::AUTHORIZATION)
        .and_then(|v| v.to_str().ok())
        .and_then(|raw| raw.strip_prefix("Bearer "))
        .map(str::trim)
        .filter(|tok| !tok.is_empty())
}

fn matches_bearer(headers: &HeaderMap, expected: &str) -> bool {
    let Some(actual) = extract_bearer(headers) else {
        return false;
    };
    constant_time_eq(actual.as_bytes(), expected.as_bytes())
}

fn constant_time_eq(a: &[u8], b: &[u8]) -> bool {
    if a.len() != b.len() {
        return false;
    }
    let mut diff = 0_u8;
    for (&x, &y) in a.iter().zip(b.iter()) {
        diff |= x ^ y;
    }
    diff == 0
}
