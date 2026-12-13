//! `/studio/api/*` 与 `/api/*` 全部路由注册（单一汇聚点）。
//!
use axum::Router;
use axum::routing::get;
use axum::routing::post;
use std::sync::Arc;
use crate::routes::AppState;

use super::*;

pub fn studio_router() -> Router<Arc<AppState>> {
    Router::new()
        .route("/studio/api/products", get(get_products))
        .route("/studio/api/register/challenge", get(register_challenge))
        .route("/studio/api/register", post(register))
        .route("/studio/api/login", post(login))
        .route("/studio/api/me", get(get_me))
        .route("/studio/api/email/status", get(email_status))
        .route("/studio/api/email/code", post(send_email_code))
        .route("/api/email/code", post(send_email_code))
        .route("/studio/api/register/email-code", post(resend_register_code))
        .route("/studio/api/email/verify", post(verify_email))
        .route("/studio/api/account/email/verify", post(verify_email))
        .route("/studio/api/account/password/reset", post(reset_password))
        .route("/api/account/password/reset", post(reset_password))
        .route("/studio/api/account/orders", get(get_account_orders))
        .route("/studio/api/points", get(get_points))
        .route("/studio/api/points/purchase", post(points_purchase))
        .route("/studio/api/points/topup", post(usdt_topup))
        .route("/studio/api/redeem", post(redeem_card))
        .route("/studio/api/orders/{order_no}", get(get_order))
        .route("/studio/api/payments/afdian", get(get_afdian))
        .route("/studio/api/payments/afdian/intents", post(create_afdian_intent))
        .route(
            "/studio/api/payments/afdian/intents/{code}/check",
            post(check_afdian_intent),
        )
        .route("/studio/api/payments/afdian/webhook", post(afdian_webhook))
        .route("/studio/api/payments/alipay", get(get_alipay))
        .route("/studio/api/payments/alipay/topups", post(create_alipay_order))
        .route("/studio/api/payments/alipay/intents", post(create_alipay_order))
        .route(
            "/studio/api/payments/alipay/orders/{number}/check",
            post(check_alipay_order),
        )
        .route("/studio/api/payments/alipay/notify", post(alipay_notify))
        .route("/studio/api/payments/stripe", get(get_stripe))
        .route("/studio/api/payments/stripe/intents", post(create_stripe_intent))
        .route(
            "/studio/api/payments/stripe/intents/{code}/check",
            post(check_stripe_intent),
        )
        .route("/studio/api/payments/stripe/webhook", post(stripe_webhook))
        .route("/api/payments/stripe/webhook", post(stripe_webhook))
        .route("/studio/api/payments/creem", get(get_creem))
        .route("/studio/api/payments/creem/intents", post(create_creem_intent))
        .route("/studio/api/payments/creem/webhook", post(creem_webhook))
        .route("/studio/api/payments/google-play", get(get_google_play))
        .route(
            "/studio/api/payments/google-play/verify",
            post(verify_google_play),
        )
        .route("/studio/api/sub/{token}/{format}", get(proxy_subscription))
        .route("/api/sub/{token}/{format}", get(proxy_subscription))
        .route("/panel/api/sub/{token}", get(proxy_panel_sub_shortcut))
        .route("/studio/api/clash/{token}", get(proxy_clash_shortcut))
        .route("/api/clash/{token}", get(proxy_clash_shortcut))
        .route("/studio/api/music/sub/{key}", get(music_subscription))
        .route("/studio/api/download/{product}", get(entitled_download))
        .route("/studio/api/verify", post(verify_client_entitlement))
        .route("/studio/api/marketing/event", post(marketing_event))
        .route("/studio/api/contact", post(create_contact_ticket))
        .route("/studio/api/proxy/quality", get(crate::proxy_health::report))
        .route("/api/proxy/quality", get(crate::proxy_health::report))
        .route("/api/proxy/official-audit", get(crate::proxy_health::official_audit))
}


