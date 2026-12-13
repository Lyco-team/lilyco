//! 原版 `lain42.top` `/studio/api/*` 商业计费与账号系统全 Rust 重写（Turso 纯 Rust SQL 持久化）。
//!
//! 100% 兼容 `/var/www/studio/assets/store.js`、`/sub/assets/ui.js`、`/assets/go-quick.js`
//! 与 `/shop/payment.html` 的请求与响应契约：
//! - 账号注册/登录（`GET /register/challenge`, `POST /register`, `POST /login`, `GET /me`）
//! - 26 款真实商品目录（`GET /products`）
//! - 爱发电 / 支付宝 / Stripe / USDT(TRC20) / 卡密兑换全套支付与充值接口
//! - 积分购买与权益自动发放（`POST /points/purchase`, `POST /redeem`）


use axum::http::{HeaderMap, StatusCode};
use axum::Json;
use base64::engine::general_purpose::URL_SAFE_NO_PAD;
use base64::Engine as _;
use ring::hmac;
use serde::Deserialize;
use serde_json::{json, Value};

use crate::routes::AppState;

pub(crate) const RAW_PRODUCTS_JSON: &str = include_str!("../../data/products.json");

pub(crate) fn err(code: StatusCode, detail: impl Into<String>) -> (StatusCode, Json<Value>) {
    (code, Json(json!({ "ok": false, "detail": detail.into() })))
}

pub(crate) fn sign_token(secret: &str, payload: &str) -> String {
    let key = hmac::Key::new(hmac::HMAC_SHA256, secret.as_bytes());
    let tag = hmac::sign(&key, payload.as_bytes());
    format!(
        "{}.{}",
        URL_SAFE_NO_PAD.encode(payload.as_bytes()),
        URL_SAFE_NO_PAD.encode(tag.as_ref())
    )
}

pub(crate) fn verify_token(secret: &str, token: &str) -> Option<String> {
    let (p_b64, sig_b64) = token.trim().split_once('.')?;
    let payload_bytes = URL_SAFE_NO_PAD.decode(p_b64).ok()?;
    let sig_bytes = URL_SAFE_NO_PAD.decode(sig_b64).ok()?;
    let key = hmac::Key::new(hmac::HMAC_SHA256, secret.as_bytes());
    hmac::verify(&key, &payload_bytes, &sig_bytes).ok()?;
    String::from_utf8(payload_bytes).ok()
}

pub(crate) fn check_admin_secret(st: &AppState, headers: &HeaderMap) -> bool {
    let Some(secret) = st.admin_secret.as_deref() else { return false };
    let Some(supplied) = headers.get("x-admin-secret") else { return false };
    let expected_key = hmac::Key::new(hmac::HMAC_SHA256, secret.as_bytes());
    let supplied_key = hmac::Key::new(hmac::HMAC_SHA256, supplied.as_bytes());
    let proof = hmac::sign(&supplied_key, b"lain42-admin");
    hmac::verify(&expected_key, b"lain42-admin", proof.as_ref()).is_ok()
}

pub(crate) fn admin_session_username(st: &AppState, headers: &HeaderMap) -> Option<String> {
    let secret = st.admin_secret.as_deref()?;
    let token = headers.get("x-admin-session")?.to_str().ok()?;
    let payload = verify_token(secret, token)?;
    let (username, issued) = payload.strip_prefix("admin|")?.split_once('|')?;
    let age = lilyco_license::current_unix_secs().checked_sub(issued.parse::<u64>().ok()?)?;
    (age < 12 * 3600 && crate::admin_routes::is_admin_name(username))
        .then(|| username.to_string())
}

pub(crate) fn hash_password(secret: &str, username: &str, password: &str) -> String {
    let key = hmac::Key::new(hmac::HMAC_SHA256, secret.as_bytes());
    let msg = format!("pw:{}:{}", username.to_ascii_lowercase(), password);
    URL_SAFE_NO_PAD.encode(hmac::sign(&key, msg.as_bytes()).as_ref())
}

pub(crate) fn extract_username(headers: &HeaderMap, secret: &str) -> Result<String, (StatusCode, Json<Value>)> {
    let auth = headers
        .get("authorization")
        .and_then(|v| v.to_str().ok())
        .unwrap_or("");
    let tok = auth
        .strip_prefix("Bearer ")
        .or_else(|| auth.strip_prefix("bearer "))
        .ok_or_else(|| err(StatusCode::UNAUTHORIZED, "请先登录网站账户"))?;
    let payload = verify_token(secret, tok)
        .ok_or_else(|| err(StatusCode::UNAUTHORIZED, "登录凭证无效或已过期"))?;
    let (user, _) = payload
        .split_once('|')
        .ok_or_else(|| err(StatusCode::UNAUTHORIZED, "登录凭证格式无效"))?;
    Ok(user.to_string())
}

pub(crate) fn catalog_json() -> Value {
    serde_json::from_str(RAW_PRODUCTS_JSON).unwrap_or_else(|_| json!({ "ok": true, "products": [] }))
}

pub(crate) fn find_product_in_catalog(code: &str) -> Option<(String, i64, f64, String)> {
    let cat = catalog_json();
    let arr = cat.get("products")?.as_array()?;
    for p in arr {
        if p.get("code").and_then(Value::as_str) == Some(code) {
            let name = p
                .get("name")
                .and_then(Value::as_str)
                .unwrap_or(code)
                .to_string();
            let points = p.get("points_price").and_then(Value::as_i64).unwrap_or(100);
            let price_cny = p
                .get("price_cny")
                .and_then(Value::as_f64)
                .unwrap_or((points as f64) / 10.0);
            let prefix = p
                .get("prefix")
                .and_then(Value::as_str)
                .unwrap_or("L42")
                .to_string();
            return Some((name, points, price_cny, prefix));
        }
    }
    None
}

// =========================================================================
// 子模块（原 1675 行单文件按职责拆分，对外 API 保持不变）
// =========================================================================

pub(crate) mod account;
pub(crate) mod auth;
pub(crate) mod catalog;
pub(crate) mod email;
pub(crate) mod entitlements;
pub(crate) mod marketing;
pub(crate) mod payments;
pub(crate) mod router;
pub(crate) mod subscription;

pub(crate) use account::*;
pub(crate) use auth::*;
pub(crate) use catalog::*;
pub(crate) use email::*;
pub(crate) use entitlements::*;
pub(crate) use marketing::*;
pub(crate) use payments::*;
pub(crate) use subscription::*;

pub use router::studio_router;
