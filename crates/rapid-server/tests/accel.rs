use std::fs;
use std::num::{NonZeroU16, NonZeroU32, NonZeroUsize};
use std::path::PathBuf;

use axum::{
    body::Body,
    http::{Request, StatusCode, header},
};
use rapid_server::{
    Api,
    accel::render_caddyfile,
    config::{
        Config, Connection, DocsRenderer, EngineKind, Http, Project, Resources, Storage, WebAccel,
    },
};
use tempfile::tempdir;
use tower::ServiceExt;

fn test_config(db_path: PathBuf, accel: WebAccel) -> Config {
    Config {
        project: Project {
            name: "accel-test".to_owned(),
        },
        http: Http {
            address: "127.0.0.1:0".parse().expect("valid addr"),
            max_body_bytes: NonZeroUsize::new(65536).expect("non-zero"),
            max_in_flight: NonZeroUsize::new(32).expect("non-zero"),
            docs_renderer: DocsRenderer::Scalar,
            accel,
        },
        storage: Storage {
            path: db_path,
            busy_timeout_ms: NonZeroU32::new(2500).expect("non-zero"),
            engine: EngineKind::Sqlite,
            connection: Connection::default(),
        },
        resources: Resources {
            max_text_bytes: NonZeroU16::new(256).expect("non-zero"),
            page_size: NonZeroU16::new(20).expect("non-zero"),
        },
    }
}

#[tokio::test]
async fn compresses_openapi_with_gzip_br_and_zstd_and_advertises_http3() {
    let dir = tempdir().expect("tempdir");
    let cfg = test_config(
        dir.path().join("db.sqlite3"),
        WebAccel {
            compression: true,
            static_dir: None,
            webp_negotiation: true,
            http3_alt_svc: Some(r#"h3=":443"; ma=86400"#.to_owned()),
        },
    );
    let app = Api::new().router(&cfg).expect("router");

    for encoding in ["gzip", "br", "zstd"] {
        let req = Request::builder()
            .uri("/openapi.json")
            .header(header::ACCEPT_ENCODING, encoding)
            .body(Body::empty())
            .expect("request");
        let res = app.clone().oneshot(req).await.expect("response");
        assert_eq!(res.status(), StatusCode::OK);
        assert_eq!(
            res.headers()
                .get(header::CONTENT_ENCODING)
                .and_then(|v| v.to_str().ok()),
            Some(encoding),
            "expected Content-Encoding: {encoding}"
        );
        assert_eq!(
            res.headers()
                .get(header::ALT_SVC)
                .and_then(|v| v.to_str().ok()),
            Some(r#"h3=":443"; ma=86400"#)
        );
        assert_eq!(
            res.headers()
                .get(header::X_CONTENT_TYPE_OPTIONS)
                .and_then(|v| v.to_str().ok()),
            Some("nosniff")
        );
    }
}

#[tokio::test]
async fn negotiates_webp_and_applies_tiered_static_cache_headers() {
    let dir = tempdir().expect("tempdir");
    let static_dir = dir.path().join("dist");
    let assets_dir = static_dir.join("assets");
    fs::create_dir_all(&assets_dir).expect("create assets");
    fs::write(static_dir.join("index.html"), "<!doctype html><h1>ok</h1>").expect("write html");
    fs::write(assets_dir.join("app.hash.js"), "console.log('ok');").expect("write js");
    fs::write(static_dir.join("hero.png"), b"PNG-RAW-DATA").expect("write png");
    fs::write(static_dir.join("hero.webp"), b"RIFF....WEBP").expect("write webp");

    let cfg = test_config(
        dir.path().join("db.sqlite3"),
        WebAccel {
            compression: true,
            static_dir: Some(static_dir),
            webp_negotiation: true,
            http3_alt_svc: None,
        },
    );
    let app = Api::new().router(&cfg).expect("router");

    // 1. Immutable cache for /assets/*
    let res = app
        .clone()
        .oneshot(
            Request::builder()
                .uri("/assets/app.hash.js")
                .body(Body::empty())
                .expect("req"),
        )
        .await
        .expect("res");
    assert_eq!(res.status(), StatusCode::OK);
    assert_eq!(
        res.headers()
            .get(header::CACHE_CONTROL)
            .and_then(|v| v.to_str().ok()),
        Some("public, max-age=31536000, immutable")
    );

    // 2. HTML shell gets no-cache
    let res = app
        .clone()
        .oneshot(
            Request::builder()
                .uri("/")
                .body(Body::empty())
                .expect("req"),
        )
        .await
        .expect("res");
    assert_eq!(res.status(), StatusCode::OK);
    assert_eq!(
        res.headers()
            .get(header::CACHE_CONTROL)
            .and_then(|v| v.to_str().ok()),
        Some("no-cache")
    );

    // 3. WebP negotiation when Accept includes image/webp
    let res = app
        .clone()
        .oneshot(
            Request::builder()
                .uri("/hero.png")
                .header(header::ACCEPT, "image/avif,image/webp,image/png,*/*")
                .body(Body::empty())
                .expect("req"),
        )
        .await
        .expect("res");
    assert_eq!(res.status(), StatusCode::OK);
    assert_eq!(
        res.headers()
            .get(header::CONTENT_TYPE)
            .and_then(|v| v.to_str().ok()),
        Some("image/webp")
    );
    let vary_values: Vec<&str> = res
        .headers()
        .get_all(header::VARY)
        .iter()
        .filter_map(|v| v.to_str().ok())
        .collect();
    assert!(
        vary_values
            .iter()
            .any(|v| v.to_ascii_lowercase().contains("accept")),
        "expected Vary to contain Accept, got {vary_values:?}"
    );
    // Images must not be double-compressed by gzip/br
    assert!(res.headers().get(header::CONTENT_ENCODING).is_none());

    // 4. Fallback to PNG when Accept does not include image/webp
    let res = app
        .oneshot(
            Request::builder()
                .uri("/hero.png")
                .header(header::ACCEPT, "image/png,*/*")
                .body(Body::empty())
                .expect("req"),
        )
        .await
        .expect("res");
    assert_eq!(res.status(), StatusCode::OK);
    assert_eq!(
        res.headers()
            .get(header::CONTENT_TYPE)
            .and_then(|v| v.to_str().ok()),
        Some("image/png")
    );
}

#[test]
fn renders_http3_caddyfile_template() {
    let caddy = render_caddyfile("cutout.lilyco42.top", "127.0.0.1:8421", Some("/srv/dist"));
    assert!(caddy.contains("/auth/*"));
    assert!(caddy.contains("encode zstd gzip"));
    assert!(caddy.contains(r#"Alt-Svc "h3=\":443\"; ma=86400""#));
    assert!(caddy.contains("precompressed zstd br gzip"));
    assert!(caddy.contains("reverse_proxy 127.0.0.1:8421"));
}

#[tokio::test]
async fn static_site_can_supply_robots_without_the_spa_fallback() {
    let dir = tempdir().unwrap();
    let dist = dir.path().join("dist");
    fs::create_dir_all(&dist).unwrap();
    fs::write(dist.join("index.html"), "<h1>Workspace</h1>").unwrap();
    let cfg = test_config(
        dir.path().join("db.sqlite3"),
        WebAccel {
            compression: false,
            static_dir: Some(dist.clone()),
            webp_negotiation: false,
            http3_alt_svc: None,
        },
    );
    for policy in [None, Some("User-agent: *\nAllow: /about/\nDisallow: /\n")] {
        if let Some(text) = policy {
            fs::write(dist.join("robots.txt"), text).unwrap();
        }
        let app = Api::new().router(&cfg).unwrap();
        let res = app
            .oneshot(Request::get("/robots.txt").body(Body::empty()).unwrap())
            .await
            .unwrap();
        assert_eq!(res.status(), StatusCode::OK);
        let body = axum::body::to_bytes(res.into_body(), 256).await.unwrap();
        assert_eq!(body, policy.unwrap_or("User-agent: *\nDisallow: /\n"));
    }
}
