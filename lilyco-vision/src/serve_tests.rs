use axum::body::{to_bytes, Body};
use axum::http::{header, Request, StatusCode};
use axum::response::Response;
use image::{GenericImageView, ImageBuffer, Rgba};
use lilyco::serve::{ServeConfig, ServeRenderer};
use serde_json::{json, Value};
use tower::ServiceExt;

async fn json_body(response: Response) -> Value {
    serde_json::from_slice(&to_bytes(response.into_body(), 1024 * 1024).await.unwrap()).unwrap()
}

#[tokio::test]
async fn crop_uses_managed_upload_job_and_download() {
    let app = super::crop_renderer(ServeRenderer::new(ServeConfig::localhost("lvision", 0)))
        .router(super::crop_registry());
    let dir = tempfile::tempdir().unwrap();
    let fixture = dir.path().join("source.png");
    let pixels = ImageBuffer::from_fn(32, 32, |x, y| Rgba([x as u8, y as u8, 120, 255]));
    crate::common::save_png(&pixels, &fixture).unwrap();

    let document = app
        .clone()
        .oneshot(Request::get("/openapi.json").body(Body::empty()).unwrap())
        .await
        .unwrap();
    let document = json_body(document).await;
    assert!(document["paths"]["/api/v1/crop"].is_null());
    assert!(document["x-lilyco-command-results"]["crop"].is_object());
    let direct = app
        .clone()
        .oneshot(Request::post("/api/v1/crop").body(Body::empty()).unwrap())
        .await
        .unwrap();
    assert_eq!(direct.status(), StatusCode::NOT_FOUND);

    let upload = app
        .clone()
        .oneshot(
            Request::post("/api/v1/managed/files?name=source.png")
                .header(header::CONTENT_TYPE, "image/png")
                .body(Body::from(std::fs::read(fixture).unwrap()))
                .unwrap(),
        )
        .await
        .unwrap();
    assert_eq!(upload.status(), StatusCode::CREATED);
    let upload = json_body(upload).await;
    let job = app
        .clone()
        .oneshot(
            Request::post("/api/v1/managed/jobs")
                .header(header::CONTENT_TYPE, "application/json")
                .body(Body::from(
                    json!({
                        "command": "crop",
                        "args": {"region": "8,4,20,14"},
                        "inputs": {"image": upload["id"]},
                        "outputs": {"out": "crop.png"}
                    })
                    .to_string(),
                ))
                .unwrap(),
        )
        .await
        .unwrap();
    assert_eq!(job.status(), StatusCode::ACCEPTED);
    let location = job.headers()[header::LOCATION].to_str().unwrap().to_owned();
    let progress = app
        .clone()
        .oneshot(
            Request::get(format!("{location}/events"))
                .body(Body::empty())
                .unwrap(),
        )
        .await
        .unwrap();
    assert_eq!(progress.status(), StatusCode::OK);
    let events = tokio::time::timeout(
        std::time::Duration::from_secs(3),
        to_bytes(progress.into_body(), 1024 * 1024),
    )
    .await
    .unwrap()
    .unwrap();
    assert!(String::from_utf8_lossy(&events).contains("\"status\":\"succeeded\""));

    let result = app
        .clone()
        .oneshot(
            Request::get(format!("{location}/artifacts/out"))
                .body(Body::empty())
                .unwrap(),
        )
        .await
        .unwrap();
    assert_eq!(result.status(), StatusCode::OK);
    let data = to_bytes(result.into_body(), 1024 * 1024).await.unwrap();
    let crop = image::load_from_memory(&data).unwrap();
    assert_eq!(crop.dimensions(), (12, 10));
    assert_eq!(crop.get_pixel(0, 0), pixels.get_pixel(8, 4).to_owned());
}
