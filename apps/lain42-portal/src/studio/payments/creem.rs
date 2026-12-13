//! Creem：配置、结账会话创建、Webhook 回调。
//!
use axum::Json;
use axum::body::Bytes;
use axum::extract::State;
use axum::http::HeaderMap;
use axum::http::StatusCode;
use serde_json::Value;
use serde_json::json;
use std::sync::Arc;
use crate::routes::AppState;

use crate::studio::*;

pub(crate) async fn get_creem(State(st): State<Arc<AppState>>) -> Json<Value> {
    let cfg = st
        .pay_config_dir
        .as_deref()
        .and_then(|d| lilyco_pay::creem::CreemConfig::from_json_file(&format!("{d}/creem.json")).ok());
    let (configured, mode, keys) = match cfg {
        Some(c) => (
            true,
            if c.test_mode { "test" } else { "live" },
            c.products.keys().cloned().collect::<Vec<_>>(),
        ),
        None => (false, "unconfigured", Vec::new()),
    };
    Json(json!({
        "ok": true,
        "configured": configured,
        "mode": mode,
        "products": keys
    }))
}

pub(crate) async fn create_creem_intent(
    State(st): State<Arc<AppState>>,
    headers: HeaderMap,
    Json(req): Json<StripeIntentReq>,
) -> Result<Json<Value>, (StatusCode, Json<Value>)> {
    let username = extract_username(&headers, &st.license_secret)?;
    let (price_cny, points_credit) = afdian_packs()
        .iter()
        .find(|p| p["product"].as_str() == Some(req.product.as_str()))
        .map(|p| {
            (
                p["price_cny"].as_f64().unwrap_or(30.0),
                p["points_credit"].as_i64().unwrap_or(300),
            )
        })
        .unwrap_or((30.0, 300));
    let price_usd = match req.product.as_str() {
        "points_cny_10" => 1.49,
        "points_cny_30" => 4.49,
        "points_cny_100" => 13.99,
        _ => ((price_cny / 7.2) * 100.0).round() / 100.0,
    };
    let local_ref = st
        .db
        .studio_create_intent(&username, "creem", &req.product, price_cny, points_credit)
        .await
        .map_err(|e| err(StatusCode::INTERNAL_SERVER_ERROR, e.to_string()))?;

    let dir = st
        .pay_config_dir
        .as_deref()
        .ok_or_else(|| err(StatusCode::SERVICE_UNAVAILABLE, "未配置 Creem 支付目录"))?;
    let cfg = lilyco_pay::creem::CreemConfig::from_json_file(&format!("{dir}/creem.json"))
        .map_err(|e| err(StatusCode::SERVICE_UNAVAILABLE, e.to_string()))?;
    let prod_c = req.product.clone();
    let ref_c = local_ref.clone();
    let session = tokio::task::spawn_blocking(move || {
        lilyco_pay::creem::create_checkout_live(
            &cfg,
            &ref_c,
            &prod_c,
            price_usd,
            points_credit,
            "https://dev.lain42.top/shop?creem=success",
        )
    })
    .await
    .map_err(|e| err(StatusCode::INTERNAL_SERVER_ERROR, e.to_string()))?
    .map_err(|e| err(StatusCode::BAD_GATEWAY, e.to_string()))?;

    Ok(Json(json!({
        "ok": true,
        "intent_id": local_ref,
        "creem_checkout_id": session.order_id,
        "checkout_url": session.checkout_url,
        "live_mode": session.live_mode,
        "price_usd": price_usd,
        "points_credit": points_credit,
        "status": "pending"
    })))
}
pub(crate) async fn creem_webhook(
    State(st): State<Arc<AppState>>,
    headers: HeaderMap,
    body: Bytes,
) -> Result<Json<Value>, (StatusCode, Json<Value>)> {
    if let Some(dir) = st.pay_config_dir.as_deref() {
        if let Ok(cfg) = lilyco_pay::creem::CreemConfig::from_json_file(&format!("{dir}/creem.json")) {
            if !cfg.webhook_secret.is_empty() {
                let sig = headers
                    .get("creem-signature")
                    .and_then(|v| v.to_str().ok())
                    .unwrap_or("");
                if !lilyco_pay::creem::verify_webhook_signature(&cfg.webhook_secret, &body, sig) {
                    return Err(err(StatusCode::UNAUTHORIZED, "Creem Webhook 签名校验失败"));
                }
            }
        }
    }
    let payload: Value = serde_json::from_slice(&body)
        .map_err(|e| err(StatusCode::BAD_REQUEST, format!("无效 JSON: {e}")))?;
    let event = payload.get("eventType").and_then(Value::as_str).unwrap_or("");
    if event == "checkout.completed" {
        let order_id = payload["object"]["request_id"]
            .as_str()
            .or_else(|| payload["object"]["metadata"]["order_id"].as_str());
        if let Some(oid) = order_id {
            let _ = st.db.studio_settle_intent_webhook(oid).await;
        }
    }
    Ok(Json(json!({ "ok": true })))
}

// =========================================================================
// 订阅链接、音乐会员源、软件下载门控与客户端验签（兼容原版 lain42.top）
// =========================================================================

