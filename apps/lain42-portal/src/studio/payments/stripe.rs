//! Stripe：配置、PaymentIntent 创建、状态查询。
//!
use serde::Deserialize;
use axum::Json;
use axum::body::Bytes;
use axum::extract::Path;
use axum::extract::State;
use axum::http::HeaderMap;
use axum::http::StatusCode;
use serde_json::Value;
use serde_json::json;
use std::sync::Arc;
use crate::routes::AppState;

use crate::studio::*;

#[derive(Deserialize)]
pub(crate) struct StripeIntentReq {
    pub(crate) product: String,
    #[serde(default)]
    pub(crate) currency: Option<String>,
}

pub(crate) async fn get_stripe(State(st): State<Arc<AppState>>) -> Json<Value> {
    let packs: Vec<Value> = afdian_packs().into_iter().skip(1).collect();
    let cfg = st
        .pay_config_dir
        .as_deref()
        .and_then(|d| lilyco_pay::stripe::StripeConfig::from_json_file(&format!("{d}/stripe.json")).ok());
    let (configured, mode) = match cfg {
        Some(c) if c.enabled => (true, c.mode),
        _ => (false, "test".to_string()),
    };
    Json(json!({
        "ok": true,
        "configured": configured,
        "webhook_configured": webhook_secret(&st).is_some(),
        "mode": mode,
        "points_per_cny": 10,
        "products": ["points_topup"],
        "packs": packs
    }))
}

pub(crate) async fn create_stripe_intent(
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
                p["price_cny"].as_f64().unwrap_or(6.0),
                p["points_credit"].as_i64().unwrap_or(60),
            )
        })
        .unwrap_or((6.0, 60));
    let mut price_usd = ((price_cny / 7.2) * 100.0).round() / 100.0;
    let currency = req.currency.unwrap_or_else(|| "USD".to_string());
    let local_ref = st
        .db
        .studio_create_intent(&username, "stripe", &req.product, price_cny, points_credit)
        .await
        .map_err(|e| err(StatusCode::INTERNAL_SERVER_ERROR, e.to_string()))?;

    let mut checkout_url: Option<String> = None;
    let mut session_id = local_ref.clone();
    let mut live_mode = false;
    if let Some(dir) = st.pay_config_dir.as_deref() {
        let cfg_path = format!("{dir}/stripe.json");
        if let Ok(cfg) = lilyco_pay::stripe::StripeConfig::from_json_file(&cfg_path) {
            if cfg.enabled {
                let prod_c = req.product.clone();
                let ref_c = local_ref.clone();
                let session = tokio::task::spawn_blocking(move || {
                    lilyco_pay::stripe::create_checkout_session_live(
                        &cfg,
                        &ref_c,
                        &prod_c,
                        price_cny,
                        points_credit,
                        "https://dev.lain42.top/shop?stripe=success",
                        "https://dev.lain42.top/shop?stripe=cancel",
                    )
                })
                .await
                .map_err(|e| err(StatusCode::INTERNAL_SERVER_ERROR, e.to_string()))?
                .map_err(|e| err(StatusCode::BAD_GATEWAY, e.to_string()))?;
                session_id = session.order_id;
                checkout_url = session.checkout_url;
                price_usd = session.amount;
                live_mode = session.live_mode;
            }
        }
    }

    Ok(Json(json!({
        "ok": true,
        "intent_id": local_ref,
        "stripe_session_id": session_id,
        "checkout_url": checkout_url,
        "live_mode": live_mode,
        "status": "pending",
        "currency": currency,
        "price_cny": price_cny,
        "price_usd": price_usd,
        "points_credit": points_credit,
        "methods": ["card", "apple_pay", "google_pay"]
    })))
}

pub(crate) async fn check_stripe_intent(
    State(st): State<Arc<AppState>>,
    headers: HeaderMap,
    Path(code): Path<String>,
) -> Result<Json<Value>, (StatusCode, Json<Value>)> {
    let username = extract_username(&headers, &st.license_secret)?;
    if code.starts_with("cs_") {
        if let Some(dir) = st.pay_config_dir.as_deref() {
            let cfg_path = format!("{dir}/stripe.json");
            if let Ok(cfg) = lilyco_pay::stripe::StripeConfig::from_json_file(&cfg_path) {
                let code_c = code.clone();
                let (paid, raw) = tokio::task::spawn_blocking(move || {
                    lilyco_pay::stripe::retrieve_session_live(&cfg, &code_c)
                })
                .await
                .map_err(|e| err(StatusCode::INTERNAL_SERVER_ERROR, e.to_string()))?
                .map_err(|e| err(StatusCode::BAD_GATEWAY, e.to_string()))?;
                if !paid {
                    return Ok(Json(json!({
                        "ok": true,
                        "intent_id": code,
                        "status": "pending",
                        "live_verified": true,
                        "detail": "Stripe 查单：订单尚未完成支付"
                    })));
                }
                if let Some(ref_id) = raw.get("client_reference_id").and_then(Value::as_str) {
                    let res = st
                        .db
                        .studio_settle_intent(&username, ref_id)
                        .await
                        .map_err(|e| err(StatusCode::NOT_FOUND, e.to_string()))?;
                    return Ok(Json(res));
                }
            }
        }
    }
    let res = st
        .db
        .studio_settle_intent(&username, &code)
        .await
        .map_err(|e| err(StatusCode::NOT_FOUND, e.to_string()))?;
    Ok(Json(res))
}


// =========================================================================
// Stripe Webhook：`Stripe-Signature`（t + v1 HMAC-SHA256）校验 + 订单闭环
// =========================================================================

/// 从 `stripe.json` 读取 `webhook_secret`（StripeConfig 结构体只认支付字段，这里单读取）。
fn webhook_secret(st: &AppState) -> Option<String> {
    let dir = st.pay_config_dir.as_deref()?;
    let raw = std::fs::read_to_string(format!("{dir}/stripe.json")).ok()?;
    let v: Value = serde_json::from_str(&raw).ok()?;
    v.get("webhook_secret")
        .and_then(Value::as_str)
        .map(|s| s.trim().to_string())
        .filter(|s| !s.is_empty())
}

/// Stripe 签名校验：`t=<unix>,v1=<hex>`，签名对象是 `"{t}.{payload}"`，容忍 5 分钟时钟偏差。
pub(crate) fn verify_stripe_signature(secret: &str, body: &[u8], header: &str, now: i64) -> bool {
    let mut ts: Option<i64> = None;
    let mut sigs: Vec<&str> = Vec::new();
    for part in header.split(',') {
        let Some((k, v)) = part.trim().split_once('=') else {
            continue;
        };
        match k {
            "t" => ts = v.trim().parse::<i64>().ok(),
            "v1" => sigs.push(v.trim()),
            _ => {}
        }
    }
    let Some(ts) = ts else { return false };
    if (now - ts).abs() > 300 || sigs.is_empty() {
        return false;
    }
    let mut signed = Vec::with_capacity(body.len() + 24);
    signed.extend_from_slice(ts.to_string().as_bytes());
    signed.push(b'.');
    signed.extend_from_slice(body);
    let key = hmac::Key::new(hmac::HMAC_SHA256, secret.as_bytes());
    let expected = hmac::sign(&key, &signed);
    sigs.iter().any(|sig| {
        let Ok(decoded) = hex_decode(sig) else {
            return false;
        };
        hmac::verify(&key, &signed, &decoded).is_ok() && decoded.as_slice() == expected.as_ref()
    })
}

fn hex_decode(s: &str) -> Result<Vec<u8>, ()> {
    if s.len() % 2 != 0 {
        return Err(());
    }
    let bytes = s.as_bytes();
    let mut out = Vec::with_capacity(bytes.len() / 2);
    let val = |c: u8| -> Result<u8, ()> {
        match c {
            b'0'..=b'9' => Ok(c - b'0'),
            b'a'..=b'f' => Ok(c - b'a' + 10),
            b'A'..=b'F' => Ok(c - b'A' + 10),
            _ => Err(()),
        }
    };
    for pair in bytes.chunks(2) {
        out.push((val(pair[0])? << 4) | val(pair[1])?);
    }
    Ok(out)
}

pub(crate) async fn stripe_webhook(
    State(st): State<Arc<AppState>>,
    headers: HeaderMap,
    body: Bytes,
) -> Result<Json<Value>, (StatusCode, Json<Value>)> {
    let secret = webhook_secret(&st);
    if let Some(secret) = secret.as_deref() {
        let sig = headers
            .get("stripe-signature")
            .and_then(|v| v.to_str().ok())
            .unwrap_or("");
        let now = lilyco_license::current_unix_secs() as i64;
        if !verify_stripe_signature(secret, &body, sig, now) {
            return Err(err(StatusCode::UNAUTHORIZED, "Stripe Webhook 签名校验失败"));
        }
    } else {
        // 未配置 webhook_secret 时拒绝事实性入账，避免伪造回调刷积分
        return Err(err(
            StatusCode::SERVICE_UNAVAILABLE,
            "Stripe Webhook 未配置 webhook_secret",
        ));
    }

    let payload: Value = serde_json::from_slice(&body)
        .map_err(|e| err(StatusCode::BAD_REQUEST, format!("无效 JSON: {e}")))?;
    let event = payload.get("type").and_then(Value::as_str).unwrap_or("");
    let object = payload.get("data").and_then(|d| d.get("object"));

    let mut settled: Option<Value> = None;
    match event {
        "checkout.session.completed" | "checkout.session.async_payment_succeeded" => {
            if let Some(obj) = object {
                let paid = obj.get("payment_status").and_then(Value::as_str) == Some("paid")
                    || obj.get("status").and_then(Value::as_str) == Some("complete");
                let reference = obj
                    .get("client_reference_id")
                    .and_then(Value::as_str)
                    .or_else(|| {
                        obj.get("metadata")
                            .and_then(|m| m.get("intent_id"))
                            .and_then(Value::as_str)
                    });
                if let (true, Some(reference)) = (paid, reference) {
                    settled = st
                        .db
                        .studio_settle_intent_webhook(reference)
                        .await
                        .ok()
                        .flatten()
                        .map(|(username, points)| json!({ "username": username, "points": points }));
                }
            }
        }
        "payment_intent.succeeded" => {
            if let Some(obj) = object {
                if let Some(reference) = obj
                    .get("metadata")
                    .and_then(|m| m.get("intent_id"))
                    .and_then(Value::as_str)
                {
                    settled = st
                        .db
                        .studio_settle_intent_webhook(reference)
                        .await
                        .ok()
                        .flatten()
                        .map(|(username, points)| json!({ "username": username, "points": points }));
                }
            }
        }
        _ => {}
    }

    Ok(Json(json!({
        "ok": true,
        "received": true,
        "event": event,
        "settled": settled,
    })))
}
