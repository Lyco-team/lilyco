//! 会员体系与 VPN 邀请裂变分销路由（零信任强类型 DTO，严禁未声明字段）。

use std::sync::Arc;

use axum::{
    extract::State,
    http::{HeaderMap, StatusCode},
    routing::{get, post},
    Json, Router,
};
use serde::{Deserialize, Serialize};
use serde_json::{json, Value};

use crate::{
    db::referral::{AdminReferralOverview, PayoutInput, ReferralDashboard, ReferralPayout},
    membership::{load_config, MembershipConfig},
    routes::{check_admin_access, AppState},
    studio_api::extract_username,
};

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct BindReferrerReq {
    invite_code: String,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct RequestPayoutReq {
    amount_cents: i64,
    payout_method: String,
    #[serde(default)]
    payout_account: String,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct AdminPayoutStatusReq {
    payout_id: i64,
    status: String,
    #[serde(default)]
    admin_note: String,
}

#[derive(Serialize)]
struct PlansResponse {
    ok: bool,
    config: MembershipConfig,
}

#[derive(Serialize)]
struct DashboardResponse {
    ok: bool,
    dashboard: ReferralDashboard,
}

#[derive(Serialize)]
struct BindResponse {
    ok: bool,
    referrer_username: String,
}

#[derive(Serialize)]
struct PayoutResponse {
    ok: bool,
    payout: ReferralPayout,
}

#[derive(Serialize)]
struct AdminOverviewResponse {
    ok: bool,
    overview: AdminReferralOverview,
}

fn api_err(status: StatusCode, msg: impl Into<String>) -> (StatusCode, Json<Value>) {
    (status, Json(json!({ "ok": false, "error": msg.into() })))
}

pub(crate) fn router() -> Router<Arc<AppState>> {
    Router::new()
        .route("/api/membership/plans", get(api_membership_plans))
        .route("/api/referral/me", get(api_referral_me))
        .route("/api/referral/bind", post(api_referral_bind))
        .route("/api/referral/payout", post(api_referral_payout))
        .route("/api/admin/referrals", get(api_admin_referrals))
        .route(
            "/api/admin/referrals/payout-status",
            post(api_admin_payout_status),
        )
}

async fn api_membership_plans() -> Json<PlansResponse> {
    Json(PlansResponse {
        ok: true,
        config: load_config().clone(),
    })
}

async fn api_referral_me(
    State(st): State<Arc<AppState>>,
    headers: HeaderMap,
) -> Result<Json<DashboardResponse>, (StatusCode, Json<Value>)> {
    let username = extract_username(&headers, &st.license_secret)?;
    let user = st
        .db
        .studio_find_user(&username)
        .await
        .map_err(|e| api_err(StatusCode::UNAUTHORIZED, e.to_string()))?;
    let dashboard = st
        .db
        .referral_dashboard(user.id, &user.username)
        .await
        .map_err(|e| api_err(StatusCode::INTERNAL_SERVER_ERROR, e.to_string()))?;
    Ok(Json(DashboardResponse {
        ok: true,
        dashboard,
    }))
}

async fn api_referral_bind(
    State(st): State<Arc<AppState>>,
    headers: HeaderMap,
    Json(req): Json<BindReferrerReq>,
) -> Result<Json<BindResponse>, (StatusCode, Json<Value>)> {
    let username = extract_username(&headers, &st.license_secret)?;
    let user = st
        .db
        .studio_find_user(&username)
        .await
        .map_err(|e| api_err(StatusCode::UNAUTHORIZED, e.to_string()))?;
    let referrer_username = st
        .db
        .bind_referrer(user.id, &user.username, &req.invite_code)
        .await
        .map_err(|e| api_err(StatusCode::BAD_REQUEST, e.to_string()))?;
    Ok(Json(BindResponse {
        ok: true,
        referrer_username,
    }))
}

async fn api_referral_payout(
    State(st): State<Arc<AppState>>,
    headers: HeaderMap,
    Json(req): Json<RequestPayoutReq>,
) -> Result<Json<PayoutResponse>, (StatusCode, Json<Value>)> {
    let username = extract_username(&headers, &st.license_secret)?;
    let user = st
        .db
        .studio_find_user(&username)
        .await
        .map_err(|e| api_err(StatusCode::UNAUTHORIZED, e.to_string()))?;
    let payout = st
        .db
        .request_referral_payout(PayoutInput {
            user_id: user.id,
            amount_cents: req.amount_cents,
            payout_method: req.payout_method,
            payout_account: req.payout_account,
        })
        .await
        .map_err(|e| api_err(StatusCode::BAD_REQUEST, e.to_string()))?;
    Ok(Json(PayoutResponse { ok: true, payout }))
}

async fn api_admin_referrals(
    State(st): State<Arc<AppState>>,
    headers: HeaderMap,
) -> Result<Json<AdminOverviewResponse>, (StatusCode, Json<Value>)> {
    check_admin_access(&st, &headers).map_err(|(s, m)| api_err(s, m))?;
    let overview = st
        .db
        .admin_referral_overview()
        .await
        .map_err(|e| api_err(StatusCode::INTERNAL_SERVER_ERROR, e.to_string()))?;
    Ok(Json(AdminOverviewResponse { ok: true, overview }))
}

async fn api_admin_payout_status(
    State(st): State<Arc<AppState>>,
    headers: HeaderMap,
    Json(req): Json<AdminPayoutStatusReq>,
) -> Result<Json<PayoutResponse>, (StatusCode, Json<Value>)> {
    check_admin_access(&st, &headers).map_err(|(s, m)| api_err(s, m))?;
    let payout = st
        .db
        .admin_update_payout_status(req.payout_id, &req.status, &req.admin_note)
        .await
        .map_err(|e| api_err(StatusCode::BAD_REQUEST, e.to_string()))?;
    Ok(Json(PayoutResponse { ok: true, payout }))
}
