#![cfg(feature = "rapid")]

use std::{fs, sync::Arc};

use axum::{
    body::{to_bytes, Body},
    http::{header, HeaderMap, HeaderValue, Request, StatusCode},
    middleware::{self, Next},
    response::{IntoResponse, Response},
};
use lilyco::{
    prelude::{GateDecision, GateRequest, Registry, SafetyPolicy, SafetyTier},
    rapid::{ApiError, Config, IntegrationError, Operation, RapidApp},
};
use lilyco_mcp::McpServer;
use schemars::JsonSchema;
use serde::{Deserialize, Serialize};
use serde_json::{json, Value};
use tower::ServiceExt;

#[derive(Deserialize, Serialize, JsonSchema)]
#[serde(deny_unknown_fields)]
struct Lookup {
    name: String,
}

#[derive(Deserialize, Serialize, JsonSchema)]
#[serde(deny_unknown_fields)]
struct Save {
    entry: Lookup,
}

fn settings(dir: &tempfile::TempDir) -> Config {
    let file = dir.path().join("Rapid.toml");
    fs::write(
        &file,
        r#"
[project]
name = "integration"
[http]
address = "127.0.0.1:0"
max_body_bytes = 256
max_in_flight = 8
[storage]
path = "test.sqlite"
busy_timeout_ms = 1000
[resources]
max_text_bytes = 256
page_size = 20
"#,
    )
    .unwrap();
    Config::load(&file).unwrap()
}

fn operations() -> RapidApp {
    let mut app = RapidApp::new();
    app.get(
        Operation::new("status", "Show status"),
        "/api/status",
        || async { Ok::<_, ApiError>("ready") },
    )
    .unwrap();
    app.get_query(
        Operation::new("find", "Look up by name"),
        "/api/find",
        |input: Lookup| async { Ok::<_, ApiError>(input) },
    )
    .unwrap();
    app.get_path(
        Operation::new("lookup", "Read a named item"),
        "/api/lookup/{name}",
        |input: Lookup| async { Ok::<_, ApiError>(input) },
    )
    .unwrap();
    app.post_json(
        Operation::new("save", "Save an entry"),
        "/api/save",
        |input: Save| async { Ok::<_, ApiError>(input) },
    )
    .unwrap();
    app.api_mut()
        .get("/api/ordinary", || async { Ok::<_, ApiError>("ordinary") })
        .unwrap();
    app
}

fn rpc(server: &McpServer, method: &str, params: Value) -> Value {
    let message = json!({"jsonrpc": "2.0", "id": 1, "method": method, "params": params});
    serde_json::from_str(&server.handle_line(&message.to_string()).unwrap()).unwrap()
}

fn call(server: &McpServer, name: &str, args: Value) -> Value {
    rpc(
        server,
        "tools/call",
        json!({"name": name, "arguments": args}),
    )
}

fn result(response: &Value) -> Value {
    serde_json::from_str(response["result"]["content"][0]["text"].as_str().unwrap()).unwrap()
}

#[test]
fn mcp_projects_only_selected_operations_with_typed_input() {
    let dir = tempfile::tempdir().unwrap();
    let runtime = tokio::runtime::Runtime::new().unwrap();
    let app = runtime
        .block_on(operations().connect(&settings(&dir)))
        .unwrap();
    let mut registry = Registry::new();
    app.register_commands(&mut registry).unwrap();
    assert!(app.register_commands(&mut registry).is_err());

    let server = McpServer::new(registry);
    let list = rpc(&server, "tools/list", json!({}));
    let tools = list["result"]["tools"].as_array().unwrap();
    let names = tools
        .iter()
        .map(|tool| tool["name"].as_str().unwrap())
        .collect::<Vec<_>>();
    assert_eq!(names, ["find", "lookup", "save", "status"]);
    assert_eq!(
        tools[0]["inputSchema"]["properties"]["input"]["$ref"],
        "#/$defs/Lookup"
    );
    assert_eq!(
        tools[0]["inputSchema"]["$defs"]["Lookup"]["properties"]["name"]["type"],
        "string"
    );
    assert_eq!(tools[0]["inputSchema"]["additionalProperties"], false);

    for (path, content_type) in [
        ("/llms.txt", "text/plain; charset=utf-8"),
        ("/.well-known/agent.json", "application/json"),
    ] {
        let response = runtime
            .block_on(
                app.router()
                    .oneshot(Request::get(path).body(Body::empty()).unwrap()),
            )
            .unwrap();
        assert_eq!(response.status(), StatusCode::OK);
        assert_eq!(response.headers()[header::CONTENT_TYPE], content_type);
        let body = runtime
            .block_on(to_bytes(response.into_body(), 16_384))
            .unwrap();
        let text = std::str::from_utf8(&body).unwrap();
        assert!(!text.contains("ordinary"));
        if path == "/llms.txt" {
            assert!(text.contains("GET /api/find"));
        } else {
            let card: Value = serde_json::from_str(text).unwrap();
            assert_eq!(
                card["skills"][0]["toolInputSchema"],
                tools[0]["inputSchema"]
            );
        }
    }

    let args = json!({"input": {"name": "猫 /? &#"}});
    assert_eq!(result(&call(&server, "find", args.clone())), args["input"]);
    assert_eq!(
        result(&call(&server, "lookup", args.clone())),
        args["input"]
    );
    assert_eq!(result(&call(&server, "status", json!({}))), "ready");
    let wrong_type = call(&server, "find", json!({"input": {"name": 1}}));
    assert_eq!(wrong_type["result"]["isError"], true);
    assert_eq!(
        call(&server, "find", json!({"input": {}, "extra": true}))["error"]["code"],
        -32602
    );

    let refused = call(
        &server,
        "save",
        json!({"input": {"entry": {"name": "allowed"}}}),
    );
    assert_eq!(refused["result"]["isError"], true);
    assert!(refused["result"]["content"][0]["text"]
        .as_str()
        .unwrap()
        .contains("安全门"));

    let response = runtime
        .block_on(
            app.router()
                .oneshot(Request::get("/api/ordinary").body(Body::empty()).unwrap()),
        )
        .unwrap();
    assert_eq!(response.status(), StatusCode::OK);
    assert!(dir.path().join("test.sqlite").is_file());
}

struct SavePolicy;

impl SafetyPolicy for SavePolicy {
    fn check(&self, request: GateRequest<'_>) -> GateDecision {
        if request.command == "save" && request.args["input"]["entry"]["name"] == "allowed" {
            return GateDecision::Allow;
        }
        GateDecision::Deny("entry is not permitted".into())
    }
}

async fn require_auth(request: Request<Body>, next: Next) -> Response {
    if request
        .headers()
        .get(header::AUTHORIZATION)
        .and_then(|v| v.to_str().ok())
        != Some("Bearer local-test")
    {
        return StatusCode::UNAUTHORIZED.into_response();
    }
    next.run(request).await
}

#[test]
fn mcp_and_http_use_the_same_router_middleware_and_typed_handler() {
    let dir = tempfile::tempdir().unwrap();
    let runtime = tokio::runtime::Runtime::new().unwrap();
    let app = runtime
        .block_on(operations().connect(&settings(&dir)))
        .unwrap()
        .map_router(|router| router.layer(middleware::from_fn(require_auth)));
    let mut registry = Registry::new().with_policy(Arc::new(SavePolicy));
    app.register_commands(&mut registry).unwrap();
    let server = McpServer::new(registry);
    let input = json!({"entry": {"name": "allowed"}});
    let response = call(&server, "save", json!({"input": input}));
    assert_eq!(response["result"]["isError"], true);
    assert!(response["result"]["content"][0]["text"]
        .as_str()
        .unwrap()
        .contains("401"));

    let mut credentials = HeaderMap::new();
    credentials.insert(
        header::AUTHORIZATION,
        HeaderValue::from_static("Bearer local-test"),
    );
    let app = app.with_credentials(credentials);
    let mut registry = Registry::new().with_policy(Arc::new(SavePolicy));
    app.register_commands(&mut registry).unwrap();
    let server = McpServer::new(registry);

    let http = runtime
        .block_on(
            app.router().oneshot(
                Request::post("/api/save")
                    .header(header::CONTENT_TYPE, "application/json")
                    .header(header::AUTHORIZATION, "Bearer local-test")
                    .body(Body::from(input.to_string()))
                    .unwrap(),
            ),
        )
        .unwrap();
    assert_eq!(http.status(), StatusCode::OK);
    let response_body = runtime.block_on(to_bytes(http.into_body(), 256)).unwrap();
    let via_http: Value = serde_json::from_slice(&response_body).unwrap();
    assert_eq!(
        result(&call(&server, "save", json!({"input": input}))),
        via_http
    );

    let extra_field = json!({"input": {"entry": {"name": "allowed"}, "other": true}});
    let response = call(&server, "save", extra_field);
    assert_eq!(response["result"]["isError"], true);
    assert!(response["result"]["content"][0]["text"]
        .as_str()
        .unwrap()
        .contains("invalid_json"));
}

#[test]
fn a_post_cannot_be_registered_as_read_only() {
    let mut app = RapidApp::new();
    let operation = Operation::new("save", "Save an entry").with_safety(SafetyTier::ReadOnly);
    let error = app
        .post_json(operation, "/api/save", |value: Save| async { Ok(value) })
        .unwrap_err();
    assert!(matches!(error, IntegrationError::ReadOnlyPost(name) if name == "save"));
}
