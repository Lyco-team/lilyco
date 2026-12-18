use std::path::{Component, Path, PathBuf};
use std::sync::Arc;

use axum::{
    Router,
    extract::Request,
    http::{HeaderValue, Method, Uri, header},
    middleware::{self, Next},
    response::Response,
};
use tower_http::{
    compression::{
        CompressionLayer,
        predicate::{DefaultPredicate, NotForContentType, Predicate},
    },
    services::{ServeDir, ServeFile},
};

use crate::config::WebAccel;

const IMMUTABLE_CACHE: HeaderValue =
    HeaderValue::from_static("public, max-age=31536000, immutable");
const MEDIA_CACHE: HeaderValue =
    HeaderValue::from_static("public, max-age=604800, stale-while-revalidate=86400");
const HTML_CACHE: HeaderValue = HeaderValue::from_static("no-cache");
const NOSNIFF: HeaderValue = HeaderValue::from_static("nosniff");
const VARY_ACCEPT: HeaderValue = HeaderValue::from_static("Accept");

#[derive(Clone)]
struct AccelState {
    static_dir: Option<PathBuf>,
    webp_negotiation: bool,
    http3_alt_svc: Option<HeaderValue>,
}

/// Apply framework-level web acceleration layers to a `Router`:
/// - Optional static SPA hosting with precompressed `.zst`/`.br`/`.gz` serving
/// - Transparent PNG/JPEG -> WebP negotiation (`Accept: image/webp` + `Vary: Accept`)
/// - Tiered `Cache-Control` headers (`/assets/*` immutable, media SWR, HTML `no-cache`)
/// - Optional HTTP/3 (QUIC) `Alt-Svc` header advertisement + `X-Content-Type-Options: nosniff`
/// - Dynamic response compression (`zstd`, `br`, `gzip`) excluding SSE and already-compressed images
pub fn apply(mut router: Router, accel: &WebAccel) -> Router {
    if let Some(dir) = &accel.static_dir {
        let index = dir.join("index.html");
        let service = ServeDir::new(dir)
            .precompressed_zstd()
            .precompressed_br()
            .precompressed_gzip()
            .fallback(ServeFile::new(index));
        router = router.fallback_service(service);
    }

    let state = Arc::new(AccelState {
        static_dir: accel.static_dir.clone(),
        webp_negotiation: accel.webp_negotiation,
        http3_alt_svc: accel
            .http3_alt_svc
            .as_deref()
            .map(str::trim)
            .filter(|v| !v.is_empty())
            .and_then(|v| HeaderValue::from_str(v).ok()),
    });

    router = router.layer(middleware::from_fn(move |req, next| {
        let state = Arc::clone(&state);
        accel_middleware(state, req, next)
    }));

    if accel.compression {
        let predicate = DefaultPredicate::new().and(NotForContentType::IMAGES);
        router = router.layer(CompressionLayer::new().compress_when(predicate));
    }

    router
}

async fn accel_middleware(state: Arc<AccelState>, mut req: Request, next: Next) -> Response {
    let method = req.method().clone();
    let original_path = req.uri().path().to_owned();
    let mut negotiated_webp = false;

    if state.webp_negotiation
        && matches!(method, Method::GET | Method::HEAD)
        && accepts_webp(req.headers().get(header::ACCEPT))
        && let Some(static_dir) = &state.static_dir
        && let Some(webp_path) = resolve_webp_sibling(static_dir, &original_path)
        && rewrite_uri_path(req.uri_mut(), &webp_path)
    {
        negotiated_webp = true;
    }

    let mut res = next.run(req).await;
    let headers = res.headers_mut();

    headers
        .entry(header::X_CONTENT_TYPE_OPTIONS)
        .or_insert(NOSNIFF);

    if let Some(alt_svc) = &state.http3_alt_svc {
        headers
            .entry(header::ALT_SVC)
            .or_insert_with(|| alt_svc.clone());
    }

    if negotiated_webp || is_negotiable_image(&original_path) {
        append_vary_accept(headers);
    }

    if matches!(method, Method::GET | Method::HEAD)
        && state.static_dir.is_some()
        && !headers.contains_key(header::CACHE_CONTROL)
        && let Some(policy) = static_cache_policy(&original_path)
    {
        headers.insert(header::CACHE_CONTROL, policy);
    }

    res
}

fn accepts_webp(accept: Option<&HeaderValue>) -> bool {
    accept
        .and_then(|v| v.to_str().ok())
        .is_some_and(|v| v.to_ascii_lowercase().contains("image/webp"))
}

fn is_negotiable_image(path: &str) -> bool {
    let lower = path.to_ascii_lowercase();
    lower.ends_with(".png") || lower.ends_with(".jpg") || lower.ends_with(".jpeg")
}

fn resolve_webp_sibling(static_dir: &Path, req_path: &str) -> Option<String> {
    if !is_negotiable_image(req_path) || req_path.contains('\0') {
        return None;
    }
    let rel = req_path.trim_start_matches('/');
    if rel.is_empty() {
        return None;
    }
    let rel_path = Path::new(rel);
    if !rel_path
        .components()
        .all(|c| matches!(c, Component::Normal(_)))
    {
        return None;
    }

    // Check `<stem>.webp` first (e.g. `hero.png` -> `hero.webp`), then `<file>.webp` (`hero.png.webp`).
    let stem_candidate = rel_path.with_extension("webp");
    if static_dir.join(&stem_candidate).is_file() {
        return Some(format!(
            "/{}",
            stem_candidate.to_string_lossy().replace('\\', "/")
        ));
    }
    let appended_rel = format!("{rel}.webp");
    if static_dir.join(&appended_rel).is_file() {
        return Some(format!("/{appended_rel}"));
    }
    None
}

fn rewrite_uri_path(uri: &mut Uri, new_path: &str) -> bool {
    let mut parts = uri.clone().into_parts();
    let path_and_query = match uri.query() {
        Some(q) => format!("{new_path}?{q}"),
        None => new_path.to_owned(),
    };
    let Ok(pq) = path_and_query.parse() else {
        return false;
    };
    parts.path_and_query = Some(pq);
    let Ok(next_uri) = Uri::from_parts(parts) else {
        return false;
    };
    *uri = next_uri;
    true
}

fn append_vary_accept(headers: &mut axum::http::HeaderMap) {
    let already_has_accept = headers
        .get_all(header::VARY)
        .iter()
        .filter_map(|v| v.to_str().ok())
        .any(|v| {
            v.split(',')
                .any(|item| item.trim().eq_ignore_ascii_case("accept"))
        });
    if !already_has_accept {
        headers.append(header::VARY, VARY_ACCEPT);
    }
}

fn static_cache_policy(path: &str) -> Option<HeaderValue> {
    if path.starts_with("/api/")
        || path == "/openapi.json"
        || path == "/docs"
        || path == "/docs/"
        || path == "/healthz"
        || path == "/readyz"
    {
        return None;
    }
    if path.starts_with("/assets/") {
        return Some(IMMUTABLE_CACHE);
    }
    let lower = path.to_ascii_lowercase();
    if lower == "/" || lower.ends_with(".html") {
        return Some(HTML_CACHE);
    }
    if lower.ends_with(".webp")
        || lower.ends_with(".avif")
        || lower.ends_with(".png")
        || lower.ends_with(".jpg")
        || lower.ends_with(".jpeg")
        || lower.ends_with(".svg")
        || lower.ends_with(".woff2")
        || lower.ends_with(".ico")
    {
        return Some(MEDIA_CACHE);
    }
    None
}

/// Generate a production Caddyfile enabling HTTP/3 (QUIC), Zstd + Gzip compression,
/// WebP negotiation, immutable asset caching, and reverse proxy to a Lilyco Rapid server.
pub fn render_caddyfile(domain: &str, upstream_addr: &str, static_dir: Option<&str>) -> String {
    let static_block = match static_dir {
        Some(dir) => format!(
            r#"
    @static_assets path /assets/*
    header @static_assets Cache-Control "public, max-age=31536000, immutable"

    @rapid path /api /api/* /auth/* /healthz /readyz
    handle @rapid {{
        reverse_proxy {upstream_addr}
    }}
    handle /openapi.json {{
        reverse_proxy {upstream_addr}
    }}
    handle /docs* {{
        reverse_proxy {upstream_addr}
    }}
    handle {{
        root * {dir}
        try_files {{path}} /index.html
        file_server {{
            precompressed zstd br gzip
        }}
    }}"#
        ),
        None => format!(
            r#"
    reverse_proxy {upstream_addr}"#
        ),
    };

    format!(
        r#"# Generated by Lilyco Rapid Web Acceleration (HTTP/3 QUIC + Zstd/Gzip + Immutable Cache)
{domain} {{
    encode zstd gzip
    header {{
        Alt-Svc "h3=\":443\"; ma=86400"
        X-Content-Type-Options "nosniff"
        Referrer-Policy "strict-origin-when-cross-origin"
    }}{static_block}
}}
"#
    )
}
