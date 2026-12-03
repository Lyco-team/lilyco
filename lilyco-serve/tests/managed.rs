use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::Arc;
use std::time::{Duration, Instant};

use axum::body::Body;
use axum::http::{header, Request, StatusCode};
use axum::response::Response;
use axum::Router;
use http_body_util::BodyExt;
use lilyco_core::prelude::*;
use lilyco_core::registry::Handler;
use lilyco_serve::{JobOptions, ServeConfig, ServeRenderer};
use serde_json::{json, Value};
use tower::ServiceExt;

const JOBS: &str = "/api/v1/managed/jobs";
const FILES: &str = "/api/v1/managed/files";

fn register(registry: &mut Registry, name: &str, args: Vec<ArgSchema>, handler: Handler) {
    let schema = CommandSchema {
        name: name.into(),
        about: "Exercise the real command registry".into(),
        args,
        subcommands: vec![],
        safety: SafetyTier::ReadOnly,
    };
    registry
        .register(RegisteredCommand::new(name, schema).with_handler(handler))
        .unwrap();
}

fn file_argument(name: &str, must_exist: bool) -> ArgSchema {
    ArgSchema {
        name: name.into(),
        about: name.into(),
        kind: ArgKind::Path { must_exist },
        required: true,
        default: None,
    }
}

async fn request(app: &Router, request: Request<Body>) -> Response {
    app.clone().oneshot(request).await.unwrap()
}

async fn json_request(app: &Router, method: &str, path: &str, data: Value) -> Response {
    request(
        app,
        Request::builder()
            .method(method)
            .uri(path)
            .header(header::CONTENT_TYPE, "application/json")
            .body(Body::from(data.to_string()))
            .unwrap(),
    )
    .await
}

async fn read_json(response: Response) -> Value {
    serde_json::from_slice(&response.into_body().collect().await.unwrap().to_bytes()).unwrap()
}

fn job_path(job: &Value) -> String {
    format!("{JOBS}/{}", job["id"].as_str().unwrap())
}

async fn wait_terminal(app: &Router, job: &str) -> Value {
    tokio::time::timeout(Duration::from_secs(3), async {
        loop {
            let response = json_request(app, "GET", job, json!({})).await;
            assert_eq!(response.status(), StatusCode::OK);
            let job = read_json(response).await;
            if matches!(
                job["status"].as_str(),
                Some("succeeded" | "failed" | "cancelled")
            ) {
                return job;
            }
            tokio::time::sleep(Duration::from_millis(5)).await;
        }
    })
    .await
    .expect("job did not reach a terminal state")
}

fn file_registry() -> Registry {
    let mut registry = Registry::new();
    register(
        &mut registry,
        "transform",
        vec![file_argument("input", true), file_argument("out", false)],
        Arc::new(|ctx, args| {
            let input = args["input"].as_str().unwrap();
            let mut data = std::fs::read(input)?;
            data.make_ascii_uppercase();
            ctx.tick(1, Some(2), "transformed");
            std::fs::write(args["out"].as_str().unwrap(), &data)?;
            // The upload is staged independently, even for commands that modify their input.
            std::fs::write(input, b"changed staging copy")?;
            Ok(json!({"bytes": data.len()}))
        }),
    );
    registry
}

#[tokio::test]
async fn upload_runs_command_downloads_artifact_and_deletes_resources() {
    let app = ServeRenderer::new(ServeConfig::localhost("test", 0)).router(file_registry());
    let upload = request(
        &app,
        Request::post(format!("{FILES}?name=input.txt"))
            .body(Body::from("hello"))
            .unwrap(),
    )
    .await;
    assert_eq!(upload.status(), StatusCode::CREATED);
    let upload = read_json(upload).await;
    assert_eq!(upload["name"], "input.txt");
    assert_eq!(upload["size"], 5);
    let submission = json!({
        "command": "transform",
        "inputs": {"input": upload["id"]},
        "outputs": {"out": "转换结果.txt"}
    });
    for _ in 0..2 {
        let response = json_request(&app, "POST", JOBS, submission.clone()).await;
        assert_eq!(response.status(), StatusCode::ACCEPTED);
        let location = response.headers()[header::LOCATION]
            .to_str()
            .unwrap()
            .to_owned();
        assert_eq!(job_path(&read_json(response).await), location);
        let job = wait_terminal(&app, &location).await;
        assert_eq!(job["status"], "succeeded", "{job}");
        assert_eq!(job["result"], json!({"bytes": 5}));
        assert_eq!(
            job["artifacts"][0],
            json!({"argument": "out", "name": "转换结果.txt", "size": 5})
        );

        let response =
            json_request(&app, "GET", &format!("{location}/artifacts/out"), json!({})).await;
        assert_eq!(response.status(), StatusCode::OK);
        assert!(response.headers()[header::CONTENT_DISPOSITION]
            .to_str()
            .unwrap()
            .contains("filename*=UTF-8''%"));
        // A response already opened before deletion can still finish streaming.
        assert_eq!(
            json_request(&app, "DELETE", &location, json!({}))
                .await
                .status(),
            StatusCode::NO_CONTENT
        );
        let bytes = response.into_body().collect().await.unwrap().to_bytes();
        assert_eq!(bytes.as_ref(), b"HELLO");
        assert_eq!(
            json_request(&app, "GET", &location, json!({}))
                .await
                .status(),
            StatusCode::NOT_FOUND
        );
    }
    let file = format!("{FILES}/{}", upload["id"].as_str().unwrap());
    assert_eq!(
        json_request(&app, "DELETE", &file, json!({}))
            .await
            .status(),
        StatusCode::NO_CONTENT
    );
    assert_eq!(
        json_request(&app, "POST", JOBS, submission).await.status(),
        StatusCode::NOT_FOUND
    );
}

#[tokio::test]
async fn managed_args_and_file_limits_are_enforced() {
    let renderer =
        ServeRenderer::new(ServeConfig::localhost("test", 0)).with_job_options(JobOptions {
            max_file_bytes: 4,
            max_entries: 1,
            ..Default::default()
        });
    let app = renderer.router(file_registry());
    for (name, bytes, status) in [
        ("..%2Fsecret.txt", "hi", StatusCode::BAD_REQUEST),
        ("big.txt", "12345", StatusCode::PAYLOAD_TOO_LARGE),
        ("good.txt", "1234", StatusCode::CREATED),
        ("extra.txt", "hi", StatusCode::SERVICE_UNAVAILABLE),
    ] {
        let response = request(
            &app,
            Request::post(format!("{FILES}?name={name}"))
                .body(Body::from(bytes))
                .unwrap(),
        )
        .await;
        assert_eq!(response.status(), status);
    }
    for body in [
        json!({"command": "transform", "args": {"input": "/some/local/file", "out": "result"}}),
        json!({"command": "transform", "outputs": {"out": "../artifact"}}),
        json!({"command": "transform", "outputs": {"input": "artifact.txt"}}),
        json!({"command": "transform", "bogus": true}),
    ] {
        let response = json_request(&app, "POST", JOBS, body).await;
        assert!(
            response.status().is_client_error(),
            "{:?}",
            response.status()
        );
        assert!(read_json(response).await["code"].is_string());
    }
}

#[tokio::test]
async fn disconnect_replays_progress_and_cancellation_is_idempotent() {
    let mut registry = Registry::new();
    register(
        &mut registry,
        "wait",
        vec![],
        Arc::new(|ctx, _| {
            ctx.tick(1, Some(2), "running");
            let started = Instant::now();
            while !ctx.is_cancelled() && started.elapsed() < Duration::from_secs(3) {
                std::thread::sleep(Duration::from_millis(5));
            }
            if ctx.is_cancelled() {
                Err(AppError::Cancelled)
            } else {
                Err(AppError::Runtime("test deadline".into()))
            }
        }),
    );
    let app = ServeRenderer::new(ServeConfig::localhost("test", 0)).router(registry);
    let response = json_request(&app, "POST", JOBS, json!({"command": "wait"})).await;
    let path = job_path(&read_json(response).await);
    let stream_path = format!("{path}/events");
    let response = json_request(&app, "GET", &stream_path, json!({})).await;
    let mut body = response.into_body();
    let frame = tokio::time::timeout(Duration::from_secs(2), body.frame())
        .await
        .unwrap()
        .unwrap()
        .unwrap();
    assert!(String::from_utf8_lossy(&frame.into_data().unwrap()).contains("id: 1"));
    drop(body);
    assert_eq!(
        read_json(json_request(&app, "GET", &path, json!({})).await).await["status"],
        "running"
    );
    assert_eq!(
        json_request(&app, "DELETE", &path, json!({}))
            .await
            .status(),
        StatusCode::CONFLICT
    );

    let cancel_path = format!("{path}/cancel");
    let response = json_request(&app, "POST", &cancel_path, json!({})).await;
    assert_eq!(read_json(response).await["status"], "cancelling");
    let terminal = wait_terminal(&app, &path).await;
    assert_eq!(terminal["status"], "cancelled");
    assert_eq!(
        read_json(json_request(&app, "POST", &cancel_path, json!({})).await).await,
        terminal
    );

    let replay = request(
        &app,
        Request::get(&stream_path)
            .header("Last-Event-ID", "1")
            .body(Body::empty())
            .unwrap(),
    )
    .await;
    let replay = replay.into_body().collect().await.unwrap().to_bytes();
    let replay = String::from_utf8_lossy(&replay);
    assert!(
        replay.contains("event: snapshot") && replay.contains("\"status\":\"cancelled\""),
        "{replay}"
    );
    assert!(!replay.contains("event: progress"));
}

#[tokio::test]
async fn expired_history_returns_snapshot_and_store_capacity_recovers() {
    let mut registry = Registry::new();
    register(
        &mut registry,
        "many",
        vec![],
        Arc::new(|ctx, _| {
            for i in 0..180 {
                ctx.tick(i, Some(180), "step");
            }
            Ok(json!("finished"))
        }),
    );
    let renderer =
        ServeRenderer::new(ServeConfig::localhost("test", 0)).with_job_options(JobOptions {
            max_entries: 1,
            retention: Duration::from_secs(1),
            ..Default::default()
        });
    let app = renderer.router(registry);
    let command = json!({"command": "many"});
    let path = job_path(&read_json(json_request(&app, "POST", JOBS, command.clone()).await).await);
    let job = wait_terminal(&app, &path).await;
    assert_eq!(job["last_event_id"], 181);
    let replay = json_request(&app, "GET", &format!("{path}/events"), json!({})).await;
    let bytes = replay.into_body().collect().await.unwrap().to_bytes();
    let text = String::from_utf8_lossy(&bytes);
    assert!(
        text.contains("id: 181") && text.contains("\"status\":\"succeeded\""),
        "{text}"
    );
    assert!(!text.contains("event: progress"));
    assert_eq!(
        json_request(&app, "POST", JOBS, command.clone())
            .await
            .status(),
        StatusCode::SERVICE_UNAVAILABLE
    );
    tokio::time::sleep(Duration::from_millis(1050)).await;
    assert_eq!(
        json_request(&app, "GET", &path, json!({})).await.status(),
        StatusCode::NOT_FOUND
    );
    assert_eq!(
        json_request(&app, "POST", JOBS, command).await.status(),
        StatusCode::ACCEPTED
    );
}

#[tokio::test]
async fn managed_auth_and_local_origin_are_checked() {
    let local = ServeRenderer::new(ServeConfig::localhost("test", 0)).router(file_registry());
    let blocked = request(
        &local,
        Request::post(format!("{FILES}?name=test.txt"))
            .header(header::ORIGIN, "https://untrusted.example")
            .body(Body::from("data"))
            .unwrap(),
    )
    .await;
    assert_eq!(blocked.status(), StatusCode::FORBIDDEN);

    let mut public_config = ServeConfig::localhost("test", 0);
    public_config.network.bind_addr = ([0, 0, 0, 0], 0).into();
    let public = ServeRenderer::new(public_config.clone()).router(file_registry());
    assert_eq!(
        json_request(&public, "POST", JOBS, json!({}))
            .await
            .status(),
        StatusCode::UNAUTHORIZED
    );

    let authenticated =
        ServeRenderer::new(public_config.with_auth_token("test-secret")).router(file_registry());
    assert_eq!(
        json_request(&authenticated, "POST", JOBS, json!({}))
            .await
            .status(),
        StatusCode::UNAUTHORIZED
    );
    let file = request(
        &authenticated,
        Request::post(format!("{FILES}?name=ok.txt"))
            .header(header::AUTHORIZATION, "Bearer test-secret")
            .body(Body::from("data"))
            .unwrap(),
    )
    .await;
    assert_eq!(file.status(), StatusCode::CREATED);
    let id = read_json(file).await;
    let path = format!("{FILES}/{}", id["id"].as_str().unwrap());
    assert_eq!(
        json_request(&authenticated, "DELETE", &path, json!({}))
            .await
            .status(),
        StatusCode::UNAUTHORIZED
    );
}

#[tokio::test]
async fn legacy_stream_panic_has_terminal_error_and_disconnect_requests_cancel() {
    let cancelled = Arc::new(AtomicBool::new(false));
    let seen = cancelled.clone();
    let mut registry = Registry::new();
    register(
        &mut registry,
        "panic",
        vec![],
        Arc::new(|_, _| panic!("test handler panic")),
    );
    register(
        &mut registry,
        "wait",
        vec![],
        Arc::new(move |ctx, _| {
            let started = Instant::now();
            while !ctx.is_cancelled() && started.elapsed() < Duration::from_secs(2) {
                std::thread::sleep(Duration::from_millis(5));
            }
            seen.store(ctx.is_cancelled(), Ordering::Relaxed);
            Err(AppError::Cancelled)
        }),
    );
    let app = ServeRenderer::new(ServeConfig::localhost("test", 0)).router(registry);
    let panic = json_request(&app, "POST", "/api/v1/panic/stream", json!({})).await;
    let bytes = panic.into_body().collect().await.unwrap().to_bytes();
    let text = String::from_utf8_lossy(&bytes);
    assert!(
        text.contains("event: error") && text.contains("panicked"),
        "{text}"
    );
    let response = json_request(&app, "POST", "/api/v1/wait/stream", json!({})).await;
    drop(response);
    tokio::time::timeout(Duration::from_secs(1), async {
        while !cancelled.load(Ordering::Relaxed) {
            tokio::time::sleep(Duration::from_millis(5)).await;
        }
    })
    .await
    .expect("legacy disconnect did not reach the executor");
}

#[tokio::test]
async fn openapi_defines_managed_schemas_and_legacy_strict_mode_is_optional() {
    let registry = || {
        let mut registry = Registry::new();
        register(
            &mut registry,
            "managed",
            vec![],
            Arc::new(|_, _| Ok(json!("legacy"))),
        );
        registry
    };
    let relaxed = ServeRenderer::new(ServeConfig::localhost("test", 0)).router(registry());
    assert_eq!(
        json_request(&relaxed, "POST", "/api/v1/managed", json!({"old": true}))
            .await
            .status(),
        StatusCode::OK
    );
    let strict = ServeRenderer::new(ServeConfig::localhost("test", 0))
        .with_strict_args(true)
        .router(registry());
    assert_eq!(
        json_request(&strict, "POST", "/api/v1/managed", json!({"old": true}))
            .await
            .status(),
        StatusCode::BAD_REQUEST
    );
    assert_eq!(
        json_request(
            &strict,
            "POST",
            JOBS,
            json!({"command": "managed", "args": {"old": true}})
        )
        .await
        .status(),
        StatusCode::BAD_REQUEST
    );
    let doc = read_json(json_request(&strict, "GET", "/openapi.json", json!({})).await).await;
    assert_eq!(doc["paths"][JOBS]["post"]["operationId"], "submit_job");
    assert_eq!(
        doc["paths"]["/api/v1/managed"]["post"]["requestBody"]["content"]["application/json"]
            ["schema"]["additionalProperties"],
        false
    );
    assert_eq!(
        doc["components"]["schemas"]["JobRequest"]["additionalProperties"],
        false
    );
    for name in [
        "JobRequest",
        "JobSnapshot",
        "JobStatus",
        "Progress",
        "FileReceipt",
    ] {
        assert!(
            doc["components"]["schemas"][name].is_object(),
            "missing {name}"
        );
    }
    fn check_refs(value: &Value, root: &Value) {
        if let Some(path) = value
            .get("$ref")
            .and_then(Value::as_str)
            .and_then(|path| path.strip_prefix('#'))
        {
            assert!(root.pointer(path).is_some(), "unresolved reference {path}");
        }
        match value {
            Value::Array(items) => items.iter().for_each(|item| check_refs(item, root)),
            Value::Object(items) => items.values().for_each(|item| check_refs(item, root)),
            _ => {}
        }
    }
    check_refs(&doc, &doc);
}
