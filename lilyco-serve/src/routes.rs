use std::collections::HashMap;
use std::convert::Infallible;
use std::path::PathBuf;
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

use axum::extract::{DefaultBodyLimit, Path, State};
use axum::http::{header, HeaderMap, HeaderValue};
use axum::response::sse::{Event, KeepAlive, Sse};
use axum::response::{Html, IntoResponse, Response};
use axum::routing::{get, post};
use axum::{Json, Router};
use lilyco_core::executor;
use lilyco_core::progress::Progress;
use lilyco_core::registry::{RegisteredCommand, Registry};
use lilyco_core::safety::SafetyTier;
use serde::Serialize;
use serde_json::{json, Value};
use tower_http::cors::{AllowOrigin, Any, CorsLayer};
use tower_http::services::{ServeDir, ServeFile};

use crate::config::ServeConfig;
use crate::error::ApiError;
use crate::openapi::{build_agent_card, build_llms_txt, build_openapi};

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
    elapsed_ms: u64,
}

/// 构建无头 Axum REST + SSE + OpenAPI 3.1 路由（带 `/docs`、限流、Body 上限、CORS 与可选静态 SPA 目录）
pub fn build_router(state: Arc<ServeState>) -> Router {
    let cors = build_cors_layer(&state.config.security.cors_origins);
    let max_body = state.config.security.max_body_bytes;
    let static_dir = state.config.network.static_dir.clone();

    let mut router = Router::new()
        .route("/health", get(health_handler))
        .route("/docs", get(docs_handler))
        .route("/openapi.json", get(openapi_handler))
        .route("/llms.txt", get(llms_txt_handler))
        .route("/.well-known/agent.json", get(agent_card_handler))
        .route("/api/v1/commands", get(list_commands_handler))
        .route("/api/v1/{cmd}", post(invoke_command_handler))
        .route("/api/v1/{cmd}/stream", post(stream_command_handler))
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
    let base = CorsLayer::new().allow_methods(Any).allow_headers(Any);
    if origins.is_empty() {
        return base.allow_origin(Any);
    }
    let parsed: Vec<HeaderValue> = origins
        .iter()
        .filter_map(|o| HeaderValue::from_str(o.trim()).ok())
        .collect();
    if parsed.is_empty() {
        base.allow_origin(Any)
    } else {
        base.allow_origin(AllowOrigin::list(parsed))
    }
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

async fn openapi_handler(State(state): State<Arc<ServeState>>) -> Json<Value> {
    Json(build_openapi(
        &state.config.service_name,
        &state.config.version,
        &state.registry,
        &state.output_schemas,
    ))
}

async fn llms_txt_handler(State(state): State<Arc<ServeState>>) -> Response {
    (
        [(header::CONTENT_TYPE, "text/plain; charset=utf-8")],
        build_llms_txt(&state.config.service_name, &state.registry),
    )
        .into_response()
}

async fn agent_card_handler(State(state): State<Arc<ServeState>>) -> Json<Value> {
    Json(build_agent_card(
        &state.config.service_name,
        &state.config.version,
        &state.registry,
    ))
}

async fn list_commands_handler(State(state): State<Arc<ServeState>>) -> Json<Value> {
    let commands: Vec<Value> = state
        .registry
        .visible()
        .map(|c| {
            json!({
                "name": c.schema.name,
                "about": c.schema.about,
                "aliases": c.aliases,
                "safety": format!("{:?}", c.schema.safety),
                "endpoint": format!("/api/v1/{}", c.schema.name),
                "stream_endpoint": format!("/api/v1/{}/stream", c.schema.name),
                "schema": c.schema.to_json_schema(),
            })
        })
        .collect();
    Json(json!({ "ok": true, "commands": commands }))
}

fn preflight_command<'a>(
    state: &'a ServeState,
    headers: &HeaderMap,
    cmd_name: &str,
    args: &Value,
) -> Result<&'a RegisteredCommand, Box<Response>> {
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
    if let Err(err) = cmd.schema.validate_args(args) {
        return Err(Box::new(ApiError::validation(err.to_string())));
    }
    Ok(cmd)
}

async fn invoke_command_handler(
    State(state): State<Arc<ServeState>>,
    headers: HeaderMap,
    Path(cmd_name): Path<String>,
    body: Option<Json<Value>>,
) -> Response {
    let started = Instant::now();
    let args = body.map(|Json(v)| v).unwrap_or_else(|| json!({}));
    let cmd = match preflight_command(&state, &headers, &cmd_name, &args) {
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

    let elapsed_ms = started.elapsed().as_millis() as u64;
    match outcome.result {
        Ok(data) => {
            eprintln!("[lilyco-serve] POST /api/v1/{cmd_name} status=200 elapsed_ms={elapsed_ms}");
            Json(CommandOk {
                ok: true,
                command: cmd.schema.name.clone(),
                data,
                telemetry,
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

/// SSE 流式执行端点：实时推送 `started / tick / log / telemetry / done / error` 事件
async fn stream_command_handler(
    State(state): State<Arc<ServeState>>,
    headers: HeaderMap,
    Path(cmd_name): Path<String>,
    body: Option<Json<Value>>,
) -> Response {
    let args = body.map(|Json(v)| v).unwrap_or_else(|| json!({}));
    let cmd = match preflight_command(&state, &headers, &cmd_name, &args) {
        Ok(c) => c,
        Err(resp) => return *resp,
    };
    let Some(handler) = cmd.handler.clone() else {
        return ApiError::runtime(format!("command `{cmd_name}` has no registered handler"));
    };

    let (tx, mut rx) = tokio::sync::mpsc::unbounded_channel::<(String, String)>();
    tokio::task::spawn_blocking(move || {
        let task = executor::spawn(handler, args);
        for ev in task.rx {
            let (ev_name, payload) = serialize_progress(&ev);
            let terminal = matches!(ev, Progress::Done { .. } | Progress::Error { .. });
            if tx.send((ev_name.to_owned(), payload)).is_err() || terminal {
                break;
            }
        }
        let _ = task.handle.join();
    });

    let stream = async_stream::stream! {
        while let Some((event_name, data)) = rx.recv().await {
            yield Ok::<Event, Infallible>(Event::default().event(event_name).data(data));
        }
    };

    Sse::new(stream)
        .keep_alive(KeepAlive::default())
        .into_response()
}

fn serialize_progress(ev: &Progress) -> (&'static str, String) {
    let name = match ev {
        Progress::Started { .. } => "started",
        Progress::Tick { .. } => "tick",
        Progress::Log { .. } => "log",
        Progress::Telemetry { .. } => "telemetry",
        Progress::Done { .. } => "done",
        Progress::Error { .. } => "error",
        _ => "event",
    };
    let payload = serde_json::to_string(ev).unwrap_or_else(|_| "{}".into());
    (name, payload)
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
            let ok = match configured_token {
                Some(expected) => matches_bearer(headers, expected),
                None => extract_bearer(headers).is_some(),
            };
            if ok {
                None
            } else {
                Some(ApiError::safety_denied(
                    "E_SAFETY_TOKEN",
                    "T2 command requires capability bearer token",
                    "Send `Authorization: Bearer <token>` header",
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
