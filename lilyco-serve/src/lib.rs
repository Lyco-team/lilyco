//! # `lilyco-serve` — 生产级无头 OpenAPI 3.1 + REST + SSE 后端
//!
//! 严格遵循「后端零 UI、前后端契约硬隔离」：
//! - `GET /docs`：Scalar OpenAPI 3.1 交互式文档（带 Bearer Authorize，媲美 FastAPI `/docs`）
//! - `GET /openapi.json`：从 `Registry` 自动导出标准 OpenAPI 3.1.0 规范（含 `/stream` 与 `bearerAuth`）
//! - `POST /api/v1/{cmd}`：同步 REST JSON 执行（含 `SafetyTier` 门控、限流、参数校验与遥测）
//! - `POST /api/v1/{cmd}/stream`：实时 SSE 流式推送（`started / tick / log / telemetry / done / error`）
//! - 支持外置 TOML 配置、CORS 白名单、Body 上限与 `with_graceful_shutdown()` 优雅停机。

mod config;
mod error;
mod jobs;
mod openapi;
mod routes;

use std::collections::HashMap;
use std::sync::Arc;

use axum::Router;
use lilyco_core::registry::Registry;
use serde_json::Value;

pub use crate::config::{NetworkConfig, SecurityConfig, ServeConfig, DEFAULT_MAX_BODY_BYTES};
pub use crate::jobs::JobOptions;
pub use crate::routes::{build_router, RateLimiter, ServeState};

/// 无头 OpenAPI 服务端渲染器。
pub struct ServeRenderer {
    config: ServeConfig,
    output_schemas: HashMap<String, Value>,
    jobs: JobOptions,
    direct: routes::DirectCommands,
}

impl ServeRenderer {
    pub fn new(config: ServeConfig) -> Self {
        Self {
            config,
            output_schemas: HashMap::new(),
            jobs: JobOptions::default(),
            direct: routes::DirectCommands::default(),
        }
    }

    /// 为指定命令声明精确的响应 `data` JSON Schema（自动写入 `/openapi.json`）
    pub fn with_output_schema(mut self, command_name: impl Into<String>, schema: Value) -> Self {
        self.output_schemas.insert(command_name.into(), schema);
        self
    }

    /// Set managed job and upload limits.
    pub fn with_job_options(mut self, options: JobOptions) -> Self {
        self.jobs = options;
        self
    }

    /// Reject undeclared arguments on the original JSON and SSE command routes.
    /// Managed submissions always reject undeclared arguments.
    pub fn with_strict_args(mut self, strict: bool) -> Self {
        self.direct.strict = strict;
        self
    }

    /// Enable direct JSON and SSE command calls. Disable for a file-based client
    /// that should supply paths only through managed file bindings.
    pub fn with_direct_commands(mut self, enabled: bool) -> Self {
        self.direct.enabled = enabled;
        self
    }

    /// 构造可测试、可挂载的 Axum Router
    pub fn router(&self, registry: Registry) -> Router {
        self.router_with_store(registry, jobs::new_store(self.jobs.clone()))
    }

    fn router_with_store(&self, registry: Registry, jobs: jobs::JobStore) -> Router {
        let limiter = self
            .config
            .security
            .rate_limit_per_sec
            .map(RateLimiter::new);
        let state = Arc::new(ServeState {
            config: self.config.clone(),
            registry,
            output_schemas: self.output_schemas.clone(),
            limiter,
        });
        routes::build_router_with(state, jobs, self.direct)
    }

    /// 启动无头 OpenAPI HTTP 服务（带优雅停机）
    pub async fn try_serve(&self, registry: Registry) -> std::io::Result<()> {
        let listener = tokio::net::TcpListener::bind(self.config.bind_addr()).await?;
        let actual = listener.local_addr()?;
        println!(
            "{} OpenAPI server ready: http://{actual}",
            self.config.service_name
        );
        println!("OpenAPI 3.1 spec       : http://{actual}/openapi.json");
        println!("Interactive Docs       : http://{actual}/docs");
        if let Some(dir) = &self.config.network.static_dir {
            println!(
                "Static SPA frontend    : {} -> http://{actual}/",
                dir.display()
            );
        }
        let jobs = jobs::new_store(self.jobs.clone());
        let app = self.router_with_store(registry, jobs.clone());
        let weak = Arc::downgrade(&jobs);
        let sweep = self.jobs.retention.clamp(
            std::time::Duration::from_secs(1),
            std::time::Duration::from_secs(60),
        );
        let sweeper = tokio::spawn(async move {
            let mut interval = tokio::time::interval(sweep);
            loop {
                interval.tick().await;
                let Some(store) = weak.upgrade() else { break };
                store.prune();
            }
        });
        let result = axum::serve(listener, app)
            .with_graceful_shutdown(async move {
                shutdown_signal().await;
                jobs.close();
            })
            .await;
        sweeper.abort();
        result
    }

    pub async fn serve(&self, registry: Registry) {
        if let Err(err) = self.try_serve(registry).await {
            eprintln!("lilyco-serve error: {err}");
        }
    }
}

async fn shutdown_signal() {
    #[cfg(unix)]
    if let Ok(mut terminate) =
        tokio::signal::unix::signal(tokio::signal::unix::SignalKind::terminate())
    {
        tokio::select! {
            _ = tokio::signal::ctrl_c() => {},
            _ = terminate.recv() => {},
        }
        return;
    }
    let _ = tokio::signal::ctrl_c().await;
}

#[cfg(test)]
mod tests {
    use super::*;
    use axum::body::Body;
    use axum::http::{Request, StatusCode};
    use http_body_util::BodyExt;
    use lilyco_core::prelude::*;
    use serde_json::{json, Value};
    use tower::ServiceExt;

    #[tokio::test]
    async fn openui_view_uses_same_contract_in_rest_and_sse() {
        let mut registry = Registry::new();
        let schema = CommandSchema {
            name: "report".into(),
            about: "Report".into(),
            args: vec![],
            subcommands: vec![],
            safety: SafetyTier::ReadOnly,
        };
        registry
            .register(
                RegisteredCommand::new("report", schema).with_handler(Arc::new(|ctx, _| {
                    for (source, streaming) in [
                        ("root = Stack([message])", true),
                        ("root = Stack([message])\nmessage = Text(\"Ready\")", false),
                    ] {
                        ctx.view(
                            "summary",
                            lilyco_core::view::Component::OpenUi {
                                source: source.into(),
                                streaming,
                            },
                        );
                    }
                    Ok(json!({ "ok": true }))
                })),
            )
            .unwrap();
        let renderer =
            ServeRenderer::new(ServeConfig::localhost("test", 0).with_auth_token("test-token"));
        let router = renderer.router(registry);
        let request = |path| {
            Request::post(path)
                .header("authorization", "Bearer test-token")
                .header("content-type", "application/json")
                .body(Body::from("{}"))
                .unwrap()
        };
        let rest = router
            .clone()
            .oneshot(request("/api/v1/report"))
            .await
            .unwrap();
        assert_eq!(rest.status(), StatusCode::OK);
        let rest: Value =
            serde_json::from_slice(&rest.into_body().collect().await.unwrap().to_bytes()).unwrap();
        assert_eq!(rest["views"]["summary"]["kind"], "open_ui");
        assert_eq!(rest["views"]["summary"]["streaming"], false);
        assert_eq!(rest["data"], json!({ "ok": true }));

        let sse = router
            .oneshot(request("/api/v1/report/stream"))
            .await
            .unwrap();
        assert_eq!(sse.status(), StatusCode::OK);
        let sse = sse.into_body().collect().await.unwrap().to_bytes();
        let wire = std::str::from_utf8(&sse).unwrap();
        let views: Vec<Value> = wire
            .lines()
            .filter_map(|line| line.strip_prefix("data: "))
            .filter_map(|line| serde_json::from_str::<Value>(line).ok())
            .filter(|event| event["type"] == "view")
            .collect();
        assert_eq!(views.len(), 2);
        assert_eq!(views[0]["component"]["streaming"], true);
        assert_eq!(views[1]["component"], rest["views"]["summary"]);
        assert!(wire.contains("event: done"));
    }

    fn sample_registry() -> Registry {
        let mut reg = Registry::new();
        let schema = CommandSchema {
            name: "ping".into(),
            about: "Ping a target".into(),
            args: vec![ArgSchema {
                name: "name".into(),
                about: "Target name".into(),
                kind: ArgKind::Text,
                required: true,
                default: None,
            }],
            subcommands: vec![],
            safety: SafetyTier::ReadOnly,
        };
        let cmd = RegisteredCommand::new("ping", schema).with_handler(Arc::new(|ctx, args| {
            let name = args.get("name").and_then(Value::as_str).unwrap_or("world");
            ctx.telemetry("target", json!(name));
            Ok(json!({ "reply": format!("pong {name}") }))
        }));
        reg.register(cmd).unwrap();

        let confirm_schema = CommandSchema {
            name: "reboot".into(),
            about: "Reboot device".into(),
            args: vec![],
            subcommands: vec![],
            safety: SafetyTier::Confirm,
        };
        reg.register(
            RegisteredCommand::new("reboot", confirm_schema)
                .with_handler(Arc::new(|_, _| Ok(json!({ "rebooted": true })))),
        )
        .unwrap();

        let hidden_schema = CommandSchema {
            name: "secret".into(),
            about: "Hidden admin command".into(),
            args: vec![],
            subcommands: vec![],
            safety: SafetyTier::ReadOnly,
        };
        let hidden = RegisteredCommand::new("secret", hidden_schema)
            .hidden(true)
            .with_handler(Arc::new(|_, _| Ok(json!({ "secret": true }))));
        reg.register(hidden).unwrap();
        reg
    }

    #[tokio::test]
    async fn openapi_and_scalar_docs_include_stream_and_bearer_scheme() {
        let renderer = ServeRenderer::new(ServeConfig::localhost("demo", 0));
        let app = renderer.router(sample_registry());

        let docs = app
            .clone()
            .oneshot(Request::get("/docs").body(Body::empty()).unwrap())
            .await
            .unwrap();
        assert_eq!(docs.status(), StatusCode::OK);
        let html = String::from_utf8(
            docs.into_body()
                .collect()
                .await
                .unwrap()
                .to_bytes()
                .to_vec(),
        )
        .unwrap();
        assert!(html.contains("@scalar/api-reference"));

        let resp = app
            .oneshot(Request::get("/openapi.json").body(Body::empty()).unwrap())
            .await
            .unwrap();
        assert_eq!(resp.status(), StatusCode::OK);
        let bytes = resp.into_body().collect().await.unwrap().to_bytes();
        let doc: Value = serde_json::from_slice(&bytes).unwrap();
        assert_eq!(doc["openapi"], "3.1.0");
        assert!(doc["paths"]["/api/v1/ping"]["post"].is_object());
        assert!(doc["paths"]["/api/v1/ping/stream"]["post"].is_object());
        assert!(doc["components"]["securitySchemes"]["bearerAuth"].is_object());
        assert!(doc["paths"]["/api/v1/secret"].is_null());
    }

    #[tokio::test]
    async fn post_command_enforces_validation_safety_and_telemetry() {
        let renderer = ServeRenderer::new(ServeConfig::localhost("demo", 0));
        let app = renderer.router(sample_registry());

        let bad = app
            .clone()
            .oneshot(
                Request::post("/api/v1/ping")
                    .header("content-type", "application/json")
                    .body(Body::from("{}"))
                    .unwrap(),
            )
            .await
            .unwrap();
        assert_eq!(bad.status(), StatusCode::BAD_REQUEST);

        let hidden = app
            .clone()
            .oneshot(
                Request::post("/api/v1/secret")
                    .header("content-type", "application/json")
                    .body(Body::from("{}"))
                    .unwrap(),
            )
            .await
            .unwrap();
        assert_eq!(hidden.status(), StatusCode::NOT_FOUND);

        let denied = app
            .clone()
            .oneshot(
                Request::post("/api/v1/reboot")
                    .header("content-type", "application/json")
                    .body(Body::from("{}"))
                    .unwrap(),
            )
            .await
            .unwrap();
        assert_eq!(denied.status(), StatusCode::FORBIDDEN);

        let ok = app
            .oneshot(
                Request::post("/api/v1/ping")
                    .header("content-type", "application/json")
                    .body(Body::from(r#"{"name":"lilyco"}"#))
                    .unwrap(),
            )
            .await
            .unwrap();
        assert_eq!(ok.status(), StatusCode::OK);
        let bytes = ok.into_body().collect().await.unwrap().to_bytes();
        let body: Value = serde_json::from_slice(&bytes).unwrap();
        assert_eq!(body["ok"], true);
        assert_eq!(body["data"]["reply"], "pong lilyco");
        assert_eq!(body["telemetry"][0]["key"], "target");
    }

    #[tokio::test]
    async fn sse_stream_emits_telemetry_and_done_events() {
        let app = ServeRenderer::new(ServeConfig::localhost("demo", 0)).router(sample_registry());
        let resp = app
            .oneshot(
                Request::post("/api/v1/ping/stream")
                    .header("content-type", "application/json")
                    .body(Body::from(r#"{"name":"stream"}"#))
                    .unwrap(),
            )
            .await
            .unwrap();
        assert_eq!(resp.status(), StatusCode::OK);
        let text = String::from_utf8(
            resp.into_body()
                .collect()
                .await
                .unwrap()
                .to_bytes()
                .to_vec(),
        )
        .unwrap();
        assert!(text.contains("event: telemetry"));
        assert!(text.contains("event: done"));
        assert!(text.contains("pong stream"));
    }

    #[tokio::test]
    async fn bearer_auth_and_rate_limit_work() {
        let cfg = ServeConfig::localhost("demo", 0)
            .with_auth_token("sec_123")
            .with_rate_limit(1);
        let app = ServeRenderer::new(cfg).router(sample_registry());

        let unauth = app
            .clone()
            .oneshot(
                Request::post("/api/v1/ping")
                    .header("content-type", "application/json")
                    .body(Body::from(r#"{"name":"a"}"#))
                    .unwrap(),
            )
            .await
            .unwrap();
        assert_eq!(unauth.status(), StatusCode::UNAUTHORIZED);

        // 2nd request within same second hits rate limit (429)
        let limited = app
            .oneshot(
                Request::post("/api/v1/ping")
                    .header("content-type", "application/json")
                    .header("authorization", "Bearer sec_123")
                    .body(Body::from(r#"{"name":"a"}"#))
                    .unwrap(),
            )
            .await
            .unwrap();
        assert_eq!(limited.status(), StatusCode::TOO_MANY_REQUESTS);
    }

    #[test]
    fn toml_config_rejects_unknown_fields() {
        let bad = "unknown_key = 1\n";
        let parsed: Result<ServeConfig, _> = toml::from_str(bad);
        assert!(parsed.is_err());
    }

    #[tokio::test]
    async fn output_schema_and_static_spa_fallback_work() {
        let dir = std::env::temp_dir().join(format!("lilyco-serve-spa-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        std::fs::write(dir.join("index.html"), "<html><body>SPA_OK</body></html>").unwrap();

        let cfg = ServeConfig::localhost("demo", 0).with_static_dir(&dir);
        let app = ServeRenderer::new(cfg)
            .with_output_schema(
                "ping",
                json!({
                    "type": "object",
                    "required": ["reply"],
                    "properties": { "reply": { "type": "string" } }
                }),
            )
            .router(sample_registry());

        // 1. OpenAPI contains exact output schema for ping
        let spec_resp = app
            .clone()
            .oneshot(Request::get("/openapi.json").body(Body::empty()).unwrap())
            .await
            .unwrap();
        let doc: Value =
            serde_json::from_slice(&spec_resp.into_body().collect().await.unwrap().to_bytes())
                .unwrap();
        assert_eq!(
            doc["paths"]["/api/v1/ping"]["post"]["responses"]["200"]["content"]["application/json"]
                ["schema"]["properties"]["data"]["properties"]["reply"]["type"],
            "string"
        );

        // 2. Unknown frontend route falls back to SPA index.html
        let spa = app
            .clone()
            .oneshot(Request::get("/dashboard/123").body(Body::empty()).unwrap())
            .await
            .unwrap();
        assert_eq!(spa.status(), StatusCode::OK);
        let html = String::from_utf8(spa.into_body().collect().await.unwrap().to_bytes().to_vec())
            .unwrap();
        assert!(html.contains("SPA_OK"));

        // 3. API routes keep priority over static fallback
        let health = app
            .oneshot(Request::get("/health").body(Body::empty()).unwrap())
            .await
            .unwrap();
        assert_eq!(health.status(), StatusCode::OK);

        let _ = std::fs::remove_dir_all(&dir);
    }
}
