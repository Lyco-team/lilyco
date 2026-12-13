//! 支付宝：配置、下单、状态查询、RSA2 异步 notify 回调。
//!
use serde::Deserialize;
use axum::Json;
use axum::body::Bytes;
use axum::extract::Path;
use axum::extract::State;
use axum::http::HeaderMap;
use axum::http::StatusCode;
use axum::response::IntoResponse;
use axum::response::Response;
use serde_json::Value;
use serde_json::json;
use std::collections::BTreeMap;
use std::sync::Arc;
use crate::routes::AppState;

use crate::studio::*;

#[derive(Deserialize)]
pub(crate) struct AlipayTopupReq {
    #[serde(default)]
    amount_cny: Option<f64>,
    #[serde(default)]
    product: Option<String>,
}

pub(crate) async fn get_alipay(State(st): State<Arc<AppState>>) -> Json<Value> {
    let live_cfg = st
        .pay_config_dir
        .as_deref()
        .and_then(|d| lilyco_pay::alipay::AlipayConfig::from_json_file(&format!("{d}/alipay.json")).ok());
    let (configured, env_str) = match live_cfg {
        Some(c) if c.enabled => (true, c.environment),
        _ => (false, "sandbox".to_string()),
    };
    Json(json!({
        "ok": true,
        "configured": configured,
        "environment": env_str,
        "products": ["points_topup"],
        "points_per_cny": 10,
        "topup_tiers_cny": [1, 5, 10, 20, 30, 50, 88, 100, 200, 300]
    }))
}

pub(crate) async fn create_alipay_order(
    State(st): State<Arc<AppState>>,
    headers: HeaderMap,
    Json(req): Json<AlipayTopupReq>,
) -> Result<Json<Value>, (StatusCode, Json<Value>)> {
    let username = extract_username(&headers, &st.license_secret)?;
    let (product, amount_cny, points_credit) = if let Some(cny) = req.amount_cny {
        ("points_topup".to_string(), cny, (cny * 10.0).round() as i64)
    } else if let Some(prod) = req.product {
        let (_, pts, cny, _) = find_product_in_catalog(&prod)
            .ok_or_else(|| err(StatusCode::BAD_REQUEST, "未知商品"))?;
        (prod, cny, pts)
    } else {
        return Err(err(StatusCode::BAD_REQUEST, "请指定充值金额或商品"));
    };
    let order_no = st
        .db
        .studio_create_intent(&username, "alipay", &product, amount_cny, points_credit)
        .await
        .map_err(|e| err(StatusCode::INTERNAL_SERVER_ERROR, e.to_string()))?;

    let mut checkout_url: Option<String> = None;
    let mut live_mode = false;
    if let Some(dir) = st.pay_config_dir.as_deref() {
        let cfg_path = format!("{dir}/alipay.json");
        if let Ok(cfg) = lilyco_pay::alipay::AlipayConfig::from_json_file(&cfg_path) {
            if cfg.enabled {
                let subject = format!("云枢智创积分充值 ({points_credit} 积分)");
                let session = lilyco_pay::alipay::build_signed_page_pay(
                    &cfg,
                    &order_no,
                    amount_cny,
                    &subject,
                    "https://dev.lain42.top/shop",
                    "https://dev.lain42.top/studio/api/payments/alipay/notify",
                )
                .map_err(|e| err(StatusCode::INTERNAL_SERVER_ERROR, e.to_string()))?;
                checkout_url = session.checkout_url;
                live_mode = session.live_mode;
            }
        }
    }

    Ok(Json(json!({
        "ok": true,
        "order_no": order_no,
        "amount_cny": amount_cny,
        "points_credit": points_credit,
        "checkout_url": checkout_url,
        "live_mode": live_mode,
        "status": "pending"
    })))
}

pub(crate) async fn check_alipay_order(
    State(st): State<Arc<AppState>>,
    headers: HeaderMap,
    Path(number): Path<String>,
) -> Result<Json<Value>, (StatusCode, Json<Value>)> {
    let username = extract_username(&headers, &st.license_secret)?;
    if let Some(dir) = st.pay_config_dir.as_deref() {
        let cfg_path = format!("{dir}/alipay.json");
        if let Ok(cfg) = lilyco_pay::alipay::AlipayConfig::from_json_file(&cfg_path) {
            if cfg.enabled {
                let num_c = number.clone();
                let (paid, raw) = tokio::task::spawn_blocking(move || {
                    lilyco_pay::alipay::query_trade_live(&cfg, &num_c)
                })
                .await
                .map_err(|e| err(StatusCode::INTERNAL_SERVER_ERROR, e.to_string()))?
                .map_err(|e| err(StatusCode::BAD_GATEWAY, e.to_string()))?;
                if !paid {
                    return Ok(Json(json!({
                        "ok": true,
                        "order_no": number,
                        "status": "pending",
                        "live_verified": true,
                        "gateway_msg": raw.get("sub_msg").or_else(|| raw.get("msg")).cloned().unwrap_or(Value::Null),
                        "detail": "支付宝官方查单：订单尚未支付成功"
                    })));
                }
            }
        }
    }
    let res = st
        .db
        .studio_settle_intent(&username, &number)
        .await
        .map_err(|e| err(StatusCode::NOT_FOUND, e.to_string()))?;
    Ok(Json(res))
}
pub(crate) async fn alipay_notify(State(st): State<Arc<AppState>>, body: Bytes) -> Response {
    let params: BTreeMap<String, String> = url::form_urlencoded::parse(&body)
        .map(|(k, v)| (k.into_owned(), v.into_owned()))
        .collect();
    if let Some(dir) = st.pay_config_dir.as_deref() {
        if let Ok(cfg) = lilyco_pay::alipay::AlipayConfig::from_json_file(&format!("{dir}/alipay.json")) {
            if !lilyco_pay::alipay::verify_notify_rsa2(&cfg, &params) {
                return (StatusCode::BAD_REQUEST, "fail").into_response();
            }
        }
    }
    let trade_status = params.get("trade_status").map(String::as_str).unwrap_or("");
    if matches!(trade_status, "TRADE_SUCCESS" | "TRADE_FINISHED") {
        if let Some(out_trade_no) = params.get("out_trade_no") {
            let _ = st.db.studio_settle_intent_webhook(out_trade_no).await;
        }
    }
    (StatusCode::OK, "success").into_response()
}

