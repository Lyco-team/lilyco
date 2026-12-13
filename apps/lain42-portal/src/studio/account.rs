//! 账户侧接口：订单列表、积分余额、积分购买、USDT 充值、卡密兑换、订单详情。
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

#[derive(Deserialize)]
pub(crate) struct PurchaseReq {
    product: String,
    #[serde(default)]
    #[allow(dead_code)]
    reference: String,
}

#[derive(Deserialize)]
pub(crate) struct RedeemReq {
    code: String,
}

#[derive(Deserialize)]
pub(crate) struct UsdtTopupReq {
    amount_usdt: f64,
}

pub(crate) async fn get_account_orders(
    State(st): State<Arc<AppState>>,
    headers: HeaderMap,
) -> Result<Json<Value>, (StatusCode, Json<Value>)> {
    let username = extract_username(&headers, &st.license_secret)?;
    let me = st
        .db
        .studio_get_me(&username)
        .await
        .map_err(|e| err(StatusCode::UNAUTHORIZED, e.to_string()))?;
    let items = me
        .get("orders")
        .and_then(Value::as_array)
        .cloned()
        .unwrap_or_default();
    Ok(Json(json!({
        "ok": true,
        "items": items,
        "next_before": Value::Null
    })))
}

pub(crate) async fn get_points(
    State(st): State<Arc<AppState>>,
    headers: HeaderMap,
) -> Result<Json<Value>, (StatusCode, Json<Value>)> {
    let username = extract_username(&headers, &st.license_secret)?;
    let me = st
        .db
        .studio_get_me(&username)
        .await
        .map_err(|e| err(StatusCode::UNAUTHORIZED, e.to_string()))?;
    Ok(Json(json!({ "ok": true, "points": me["points"] })))
}

pub(crate) async fn points_purchase(
    State(st): State<Arc<AppState>>,
    headers: HeaderMap,
    Json(req): Json<PurchaseReq>,
) -> Result<Json<Value>, (StatusCode, Json<Value>)> {
    let username = extract_username(&headers, &st.license_secret)?;
    if req.product.starts_with("paodou_") {
        return Err(err(
            StatusCode::CONFLICT,
            "校园跑权益由主站发放，请前往 https://lain42.top/shop 购买",
        ));
    }
    let (_name, points_price, _cny, prefix) = find_product_in_catalog(&req.product)
        .ok_or_else(|| err(StatusCode::BAD_REQUEST, format!("未知商品: {}", req.product)))?;
    let res = st
        .db
        .studio_purchase_with_points(&username, &req.product, points_price, &prefix)
        .await
        .map_err(|e| err(StatusCode::BAD_REQUEST, e.to_string()))?;
    Ok(Json(res))
}

pub(crate) async fn usdt_topup(
    State(st): State<Arc<AppState>>,
    headers: HeaderMap,
    Json(req): Json<UsdtTopupReq>,
) -> Result<Json<Value>, (StatusCode, Json<Value>)> {
    let username = extract_username(&headers, &st.license_secret)?;
    if !(1.0..=1000.0).contains(&req.amount_usdt) {
        return Err(err(StatusCode::BAD_REQUEST, "USDT 金额需在 1 ~ 1000 之间"));
    }
    let points_credit = (req.amount_usdt * 10.0).round() as i64;
    let order_no = st
        .db
        .studio_create_intent(
            &username,
            "usdt",
            "points_topup",
            req.amount_usdt,
            points_credit,
        )
        .await
        .map_err(|e| err(StatusCode::INTERNAL_SERVER_ERROR, e.to_string()))?;
    Ok(Json(json!({
        "ok": true,
        "order_no": order_no,
        "wallet": "TKL9TuXXHu9oubcH36SndwKXwp3W1fxzUJ",
        "amount_usdt": req.amount_usdt,
        "points_credit": points_credit,
        "status": "pending"
    })))
}

pub(crate) async fn redeem_card(
    State(st): State<Arc<AppState>>,
    headers: HeaderMap,
    Json(req): Json<RedeemReq>,
) -> Result<Json<Value>, (StatusCode, Json<Value>)> {
    let username = extract_username(&headers, &st.license_secret)?;
    let res = st
        .db
        .studio_redeem_card(&username, req.code.trim())
        .await
        .map_err(|e| err(StatusCode::BAD_REQUEST, e.to_string()))?;
    Ok(Json(res))
}

pub(crate) async fn get_order(
    State(st): State<Arc<AppState>>,
    headers: HeaderMap,
    Path(order_no): Path<String>,
) -> Result<Json<Value>, (StatusCode, Json<Value>)> {
    let username = extract_username(&headers, &st.license_secret)?;
    let res = st
        .db
        .studio_get_order(&username, &order_no)
        .await
        .map_err(|e| err(StatusCode::NOT_FOUND, e.to_string()))?;
    Ok(Json(res))
}

