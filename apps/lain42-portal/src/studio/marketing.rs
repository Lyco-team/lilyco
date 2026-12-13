//! 营销埋点与客服工单。
//!
use axum::Json;
use axum::extract::State;
use axum::http::StatusCode;
use serde::Deserialize;
use serde_json::Value;
use serde_json::json;
use std::sync::Arc;
use crate::routes::AppState;

use super::*;

pub(crate) async fn marketing_event() -> Json<Value> {
    Json(json!({ "ok": true }))
}

#[derive(Deserialize)]
pub(crate) struct ContactTicketReq {
    #[serde(default)]
    body: String,
    #[serde(default)]
    contact: String,
    #[serde(default)]
    order_no: String,
    #[serde(default)]
    kind: String,
}

pub(crate) async fn create_contact_ticket(
    State(st): State<Arc<AppState>>,
    Json(req): Json<ContactTicketReq>,
) -> Result<Json<Value>, (StatusCode, Json<Value>)> {
    let body = req.body.trim();
    if body.len() < 5 || body.len() > 4000 {
        return Err(err(StatusCode::BAD_REQUEST, "问题描述需在 5-4000 字之间"));
    }
    let contact = req.contact.trim();
    if contact.is_empty() || contact.len() > 120 {
        return Err(err(StatusCode::BAD_REQUEST, "请填写有效的联系方式（微信/QQ/邮箱）"));
    }
    let kind = if req.kind.trim().is_empty() {
        "售后支持"
    } else {
        req.kind.trim()
    };
    let ticket_id = st
        .db
        .create_contact_ticket(kind, contact, req.order_no.trim(), body)
        .await
        .map_err(|e| err(StatusCode::INTERNAL_SERVER_ERROR, e.to_string()))?;
    Ok(Json(json!({
        "ok": true,
        "ticket_id": ticket_id,
        "message": "工单已提交，管理员将尽快联系处理"
    })))
}

// =========================================================================
// 异步支付 Webhook 回调（支付宝 RSA2 / 爱发电 / Creem）
// =========================================================================

