//! 软件下载门控与客户端离线验签（HMAC 回执）。
//!
use axum::Json;
use axum::extract::Path;
use axum::extract::State;
use axum::http::HeaderMap;
use axum::http::StatusCode;
use serde::Deserialize;
use serde_json::Value;
use serde_json::json;
use std::sync::Arc;
use crate::routes::AppState;

use super::*;

pub(crate) async fn entitled_download(
    State(st): State<Arc<AppState>>,
    headers: HeaderMap,
    Path(product): Path<String>,
) -> Result<Json<Value>, (StatusCode, Json<Value>)> {
    let username = extract_username(&headers, &st.license_secret)?;
    let has = st
        .db
        .studio_user_has_entitlement(&username, &product)
        .await
        .map_err(|e| err(StatusCode::INTERNAL_SERVER_ERROR, e.to_string()))?;
    if !has {
        return Err(err(
            StatusCode::FORBIDDEN,
            format!("当前账户未持有商品 `{product}` 的生效权益，请先购买"),
        ));
    }
    let kuake_base = std::env::var("LAIN_KUAKE_URL").ok();
    Ok(Json(json!({
        "ok": true,
        "product": product,
        "username": username,
        "storage_backend": if kuake_base.is_some() { "kuake-studio" } else { "direct" },
        "download_url": format!("/downloads/{product}/latest")
    })))
}

#[derive(Deserialize)]
pub(crate) struct VerifyClientReq {
    #[serde(default)]
    license_key: String,
    #[serde(default)]
    product: String,
}

pub(crate) async fn verify_client_entitlement(
    State(st): State<Arc<AppState>>,
    headers: HeaderMap,
    Json(req): Json<VerifyClientReq>,
) -> Result<Json<Value>, (StatusCode, Json<Value>)> {
    let (username, product) = if !req.license_key.trim().is_empty() {
        let (u, p, _) = st
            .db
            .studio_find_active_entitlement_by_key(req.license_key.trim())
            .await
            .map_err(|e| err(StatusCode::INTERNAL_SERVER_ERROR, e.to_string()))?
            .ok_or_else(|| err(StatusCode::FORBIDDEN, "授权码无效或已撤销"))?;
        (u, p)
    } else {
        let u = extract_username(&headers, &st.license_secret)?;
        let p = req.product.trim().to_string();
        if p.is_empty()
            || !st
                .db
                .studio_user_has_entitlement(&u, &p)
                .await
                .unwrap_or(false)
        {
            return Err(err(StatusCode::FORBIDDEN, "未找到该产品的生效权益"));
        }
        (u, p)
    };
    let now = lilyco_license::current_unix_secs();
    let receipt = sign_token(&st.license_secret, &format!("rcpt|{username}|{product}|{now}"));
    Ok(Json(json!({
        "ok": true,
        "valid": true,
        "username": username,
        "product": product,
        "issued_unix": now,
        "receipt": receipt
    })))
}

