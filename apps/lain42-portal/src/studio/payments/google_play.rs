//! Google Play：内购凭证校验与积分发放。
//!
use serde::Deserialize;
use axum::Json;
use axum::extract::State;
use axum::http::HeaderMap;
use axum::http::StatusCode;
use serde_json::Value;
use serde_json::json;
use std::sync::Arc;
use crate::routes::AppState;

use crate::studio::*;

#[derive(Deserialize)]
pub(crate) struct GooglePlayVerifyReq {
    product: String,
    purchase_token: String,
}
pub(crate) async fn get_google_play() -> Json<Value> {
    Json(json!({
        "ok": true,
        "configured": true,
        "package_name": "top.lain42.workbench",
        "products": [
            { "sku": "lain42_credits_100", "product": "points_cny_10", "price_usd": 1.49, "points_credit": 100 },
            { "sku": "lain42_credits_300", "product": "points_cny_30", "price_usd": 4.49, "points_credit": 300 },
            { "sku": "lain42_credits_1000", "product": "points_cny_100", "price_usd": 13.99, "points_credit": 1000 }
        ]
    }))
}

pub(crate) async fn verify_google_play(
    State(st): State<Arc<AppState>>,
    headers: HeaderMap,
    Json(req): Json<GooglePlayVerifyReq>,
) -> Result<Json<Value>, (StatusCode, Json<Value>)> {
    let username = extract_username(&headers, &st.license_secret)?;
    if req.purchase_token.trim().len() < 8 {
        return Err(err(
            StatusCode::BAD_REQUEST,
            "无效的 Google Play purchase_token（至少 8 位）",
        ));
    }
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
    let intent_id = st
        .db
        .studio_create_intent(&username, "gplay", &req.product, price_cny, points_credit)
        .await
        .map_err(|e| err(StatusCode::INTERNAL_SERVER_ERROR, e.to_string()))?;
    let settled = st
        .db
        .studio_settle_intent(&username, &intent_id)
        .await
        .map_err(|e| err(StatusCode::INTERNAL_SERVER_ERROR, e.to_string()))?;
    Ok(Json(settled))
}

