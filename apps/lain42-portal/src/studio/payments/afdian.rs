//! 爱发电：套餐目录、下单意图、状态查询、异步 Webhook 回调。
//!
use serde::Deserialize;
use axum::Json;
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
pub(crate) struct AfdianIntentReq {
    product: String,
    #[serde(default)]
    #[allow(dead_code)]
    reference: String,
}

pub(crate) fn afdian_plan_meta(code: &str) -> Option<(&'static str, &'static str)> {
    match code {
        "points_cny_1" => Some(("e1fd2b18c51f11f1ab605254001e7c00", "e20973b4c51f11f1bb655254001e7c00")),
        "points_cny_5" => Some(("31d573fccc9b11f1bf2a52540025c377", "31ddfd74cc9b11f1b53252540025c377")),
        "points_cny_6" => Some(("9c87957cc52011f1a8d352540025c377", "9c9024bcc52011f1aa6752540025c377")),
        "points_cny_10" => Some(("472586cacc9b11f18df25254001e7c00", "472f462ecc9b11f1b0295254001e7c00")),
        "points_cny_30" => Some(("b3718c5cc52011f1bb7b52540025c377", "b379cdf4c52011f192f052540025c377")),
        "points_cny_45" => Some(("63f94afacc9d11f19fbe5254001e7c00", "6402a582cc9d11f185b65254001e7c00")),
        "points_cny_100" => Some(("bb7d58f4c52011f1a29c5254001e7c00", "bb86d898c52011f1b5d95254001e7c00")),
        "points_cny_200" => Some(("c9ac6992c52011f1b38b5254001e7c00", "c9b4db18c52011f1a4de5254001e7c00")),
        "points_cny_300" => Some(("d603735cc52011f18cc652540025c377", "d60d17e0c52011f1881e52540025c377")),
        "points_cny_1000" => Some(("e4a89d38c52011f1b0825254001e7c00", "e4b2ebeec52011f1b6215254001e7c00")),
        _ => None,
    }
}

pub(crate) fn afdian_packs() -> Vec<Value> {
    let tiers = [
        ("points_cny_1", "10 积分", 1, 10),
        ("points_cny_5", "50 积分", 5, 50),
        ("points_cny_6", "60 积分", 6, 60),
        ("points_cny_10", "100 积分", 10, 100),
        ("points_cny_30", "300 积分", 30, 300),
        ("points_cny_45", "450 积分", 45, 450),
        ("points_cny_100", "1000 积分", 100, 1000),
        ("points_cny_200", "2000 积分", 200, 2000),
        ("points_cny_300", "3000 积分", 300, 3000),
        ("points_cny_1000", "10000 积分", 1000, 10000),
    ];
    tiers
        .iter()
        .map(|(code, name, cny, pts)| {
            json!({
                "product": code,
                "name": name,
                "price_cny": cny,
                "points_credit": pts
            })
        })
        .collect()
}
pub(crate) async fn get_afdian() -> Json<Value> {
    let packs = afdian_packs();
    Json(json!({
        "ok": true,
        "configured": true,
        "points_per_cny": 10,
        "products": packs,
        "packs": packs
    }))
}

pub(crate) async fn create_afdian_intent(
    State(st): State<Arc<AppState>>,
    headers: HeaderMap,
    Json(req): Json<AfdianIntentReq>,
) -> Result<Json<Value>, (StatusCode, Json<Value>)> {
    let username = extract_username(&headers, &st.license_secret)?;
    let (price_cny, points_credit) = afdian_packs()
        .iter()
        .find(|p| p["product"].as_str() == Some(req.product.as_str()))
        .map(|p| {
            (
                p["price_cny"].as_f64().unwrap_or(10.0),
                p["points_credit"].as_i64().unwrap_or(100),
            )
        })
        .or_else(|| find_product_in_catalog(&req.product).map(|(_, pts, cny, _)| (cny, pts)))
        .ok_or_else(|| err(StatusCode::BAD_REQUEST, format!("不支持的爱发电商品: {}", req.product)))?;

    let intent_id = st
        .db
        .studio_create_intent(&username, "afdian", &req.product, price_cny, points_credit)
        .await
        .map_err(|e| err(StatusCode::INTERNAL_SERVER_ERROR, e.to_string()))?;

    let checkout_url = if let Some((plan_id, sku_id)) = afdian_plan_meta(&req.product) {
        format!(
            "https://afdian.com/order/create?plan_id={plan_id}&product_type=1&month=1&custom_order_id={intent_id}&sku=%5B%7B%22sku_id%22%3A%22{sku_id}%22%2C%22count%22%3A1%7D%5D"
        )
    } else {
        format!(
            "https://afdian.com/order/create?custom_order_id={intent_id}&remark={intent_id}"
        )
    };
    Ok(Json(json!({
        "ok": true,
        "intent_id": intent_id,
        "product": req.product,
        "price_cny": price_cny,
        "points_credit": points_credit,
        "automatic_binding": true,
        "automatic_checkout_url": checkout_url,
        "status": "pending"
    })))
}

pub(crate) async fn check_afdian_intent(
    State(st): State<Arc<AppState>>,
    headers: HeaderMap,
    Path(code): Path<String>,
) -> Result<Json<Value>, (StatusCode, Json<Value>)> {
    let username = extract_username(&headers, &st.license_secret)?;
    if let Some(dir) = st.pay_config_dir.as_deref() {
        let cfg_path = format!("{dir}/afdian.json");
        if let Ok(cfg) = lilyco_pay::afdian::AfdianConfig::from_json_file(&cfg_path) {
            let code_c = code.clone();
            let live = tokio::task::spawn_blocking(move || {
                lilyco_pay::afdian::query_order_live(&cfg, &code_c)
            })
            .await
            .map_err(|e| err(StatusCode::INTERNAL_SERVER_ERROR, e.to_string()))?
            .map_err(|e| err(StatusCode::BAD_GATEWAY, e.to_string()))?;
            if !live.0 {
                return Ok(Json(json!({
                    "ok": true,
                    "intent_id": code,
                    "status": "pending",
                    "live_verified": true,
                    "detail": "暂未在爱发电 OpenAPI 查到已付款订单（如刚付款请 5 秒后重试）"
                })));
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
pub(crate) async fn afdian_webhook(State(st): State<Arc<AppState>>, Json(payload): Json<Value>) -> Json<Value> {
    let order = &payload["data"]["order"];
    let status = order.get("status").and_then(Value::as_i64).unwrap_or(0);
    if status == 2 {
        let custom = order
            .get("custom_order_id")
            .and_then(Value::as_str)
            .filter(|s| !s.is_empty())
            .or_else(|| order.get("remark").and_then(Value::as_str));
        if let Some(intent_id) = custom {
            let _ = st.db.studio_settle_intent_webhook(intent_id.trim()).await;
        }
    }
    Json(json!({ "ec": 200, "em": "" }))
}

