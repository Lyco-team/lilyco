//! 对标 moji.lilyco42.top 的 Resend 邮件服务：邮箱绑定验证码、密码重置、付款回执与优惠广播。

use std::sync::Arc;

use axum::{
    extract::State,
    http::{HeaderMap, StatusCode},
    routing::{get, post},
    Json, Router,
};
use base64::engine::general_purpose::URL_SAFE_NO_PAD;
use base64::Engine;
use ring::{hmac, rand::{SecureRandom, SystemRandom}};
use serde::{Deserialize, Serialize};
use serde_json::{json, Value};

use crate::{
    db::DbError,
    routes::{check_admin_access, AppState},
    studio_api::{extract_username, hash_password},
};

#[derive(Debug, Clone)]
struct ResendConfig {
    api_key: String,
    from: String,
}

fn load_resend_config() -> Option<ResendConfig> {
    let api_key = std::env::var("LAIN_RESEND_API_KEY").ok()?;
    let from = std::env::var("LAIN_EMAIL_FROM").ok()?;
    if api_key.trim().is_empty() || from.trim().is_empty() {
        return None;
    }
    Some(ResendConfig {
        api_key: api_key.trim().to_string(),
        from: from.trim().to_string(),
    })
}

pub fn email_enabled() -> bool {
    load_resend_config().is_some()
}

fn is_valid_email(raw: &str) -> bool {
    let s = raw.trim();
    if s.len() < 5 || s.len() > 254 || !s.is_ascii() {
        return false;
    }
    let Some((local, domain)) = s.split_once('@') else {
        return false;
    };
    !local.is_empty() && domain.contains('.') && !domain.starts_with('.') && !domain.ends_with('.')
}

fn gen_code_8() -> Result<String, String> {
    let rng = SystemRandom::new();
    let mut bytes = [0u8; 4];
    rng.fill(&mut bytes)
        .map_err(|_| "生成随机验证码失败".to_string())?;
    Ok(format!(
        "{:02X}{:02X}{:02X}{:02X}",
        bytes[0], bytes[1], bytes[2], bytes[3]
    ))
}

fn hash_code(secret: &str, scope: &str, code: &str) -> String {
    let key = hmac::Key::new(hmac::HMAC_SHA256, secret.as_bytes());
    let msg = format!("email-code:{scope}:{}", code.trim().to_ascii_uppercase());
    URL_SAFE_NO_PAD.encode(hmac::sign(&key, msg.as_bytes()).as_ref())
}

fn send_via_resend(cfg: &ResendConfig, to: &str, subject: &str, text: &str) -> Result<(), String> {
    let payload = json!({
        "from": cfg.from,
        "to": [to],
        "subject": subject,
        "text": text
    });
    let resp = ureq::post("https://api.resend.com/emails")
        .header("Authorization", &format!("Bearer {}", cfg.api_key))
        .header("Content-Type", "application/json")
        // Resend 前端有 Cloudflare 校验：默认 ureq UA 会被 403/422 拦截。
        .header("User-Agent", "lain42-portal/1.0")
        .send_json(&payload)
        .map_err(|e| format!("邮件网关请求失败: {e}"))?;
    if resp.status().as_u16() >= 400 {
        return Err(format!("邮件服务返回异常状态: {}", resp.status()));
    }
    Ok(())
}

/// 异步发送付款成功通知（非阻塞，不干扰正常下单）。
pub fn spawn_payment_receipt(
    to_email: String,
    username: String,
    product: String,
    order_no: String,
    amount_cny: f64,
) {
    let Some(cfg) = load_resend_config() else {
        return;
    };
    if !is_valid_email(&to_email) {
        return;
    }
    tokio::task::spawn_blocking(move || {
        let subject = format!("Lain42 · 付款与开通成功（{product}）");
        let text = format!(
            "你好 {username}：\n\n你购买的 {product}（¥{amount_cny:.2}）已开通成功。\n订单号：{order_no}\n\n登录控制台查看订阅与会员福利：https://dev.lain42.top/membership\n免费漫画：https://moji.lilyco42.top\n无损音乐：https://lain42.top/lyco-music/\n"
        );
        let _ = send_via_resend(&cfg, &to_email, &subject, &text);
    });
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct SendEmailCodeReq {
    email: String,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct VerifyEmailCodeReq {
    code: String,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct SendResetCodeReq {
    email: String,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct ConfirmResetReq {
    email: String,
    code: String,
    new_password: String,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct BroadcastReq {
    subject: String,
    body: String,
    #[serde(default)]
    limit: Option<usize>,
}

#[derive(Serialize)]
struct EmailStatusResp {
    ok: bool,
    enabled: bool,
}

fn api_err(status: StatusCode, msg: impl Into<String>) -> (StatusCode, Json<Value>) {
    (status, Json(json!({ "ok": false, "error": msg.into() })))
}

pub(crate) fn router() -> Router<Arc<AppState>> {
    Router::new()
        .route("/api/email/status", get(api_email_status))
        .route(
            "/studio/api/account/email/send-code",
            post(api_send_bind_email_code),
        )
        .route(
            "/studio/api/account/email/verify",
            post(api_verify_bind_email_code),
        )
        .route(
            "/studio/api/password/send-reset",
            post(api_send_password_reset),
        )
        .route("/studio/api/password/reset", post(api_confirm_password_reset))
        .route(
            "/api/admin/notifications/broadcast",
            post(api_admin_broadcast),
        )
}

async fn api_email_status() -> Json<EmailStatusResp> {
    Json(EmailStatusResp {
        ok: true,
        enabled: email_enabled(),
    })
}

async fn api_send_bind_email_code(
    State(st): State<Arc<AppState>>,
    headers: HeaderMap,
    Json(req): Json<SendEmailCodeReq>,
) -> Result<Json<Value>, (StatusCode, Json<Value>)> {
    let Some(cfg) = load_resend_config() else {
        return Err(api_err(
            StatusCode::SERVICE_UNAVAILABLE,
            "邮件服务暂未启用（请配置 LAIN_RESEND_API_KEY 与 LAIN_EMAIL_FROM）",
        ));
    };
    let username = extract_username(&headers, &st.license_secret)?;
    let user = st
        .db
        .studio_find_user(&username)
        .await
        .map_err(|e| api_err(StatusCode::UNAUTHORIZED, e.to_string()))?;
    let email = req.email.trim().to_ascii_lowercase();
    if !is_valid_email(&email) {
        return Err(api_err(StatusCode::BAD_REQUEST, "请输入有效的邮箱地址"));
    }
    let code = gen_code_8().map_err(|e| api_err(StatusCode::INTERNAL_SERVER_ERROR, e))?;
    let code_hash = hash_code(&st.license_secret, &format!("bind:{}", user.id), &code);
    st.db
        .store_email_code(user.id, &email, "bind_email", &code_hash)
        .await
        .map_err(|e| api_err(StatusCode::TOO_MANY_REQUESTS, e.to_string()))?;

    let to = email.clone();
    let subject = "Lain42 · 邮箱绑定验证码".to_string();
    let text = format!(
        "你好 {}：\n\n你的 Lain42 邮箱绑定验证码是：{}（15 分钟内有效）。\n如非本人操作请忽略。\n",
        user.username, code
    );
    tokio::task::spawn_blocking(move || send_via_resend(&cfg, &to, &subject, &text))
        .await
        .map_err(|_| api_err(StatusCode::INTERNAL_SERVER_ERROR, "邮件任务调度失败"))?
        .map_err(|e| api_err(StatusCode::SERVICE_UNAVAILABLE, e))?;

    Ok(Json(json!({ "ok": true, "message": "验证码已发送，请查收邮箱" })))
}

async fn api_verify_bind_email_code(
    State(st): State<Arc<AppState>>,
    headers: HeaderMap,
    Json(req): Json<VerifyEmailCodeReq>,
) -> Result<Json<Value>, (StatusCode, Json<Value>)> {
    let username = extract_username(&headers, &st.license_secret)?;
    let user = st
        .db
        .studio_find_user(&username)
        .await
        .map_err(|e| api_err(StatusCode::UNAUTHORIZED, e.to_string()))?;
    let code_hash = hash_code(&st.license_secret, &format!("bind:{}", user.id), &req.code);
    let email = st
        .db
        .verify_email_code(user.id, "bind_email", &code_hash)
        .await
        .map_err(|e| api_err(StatusCode::BAD_REQUEST, e.to_string()))?;
    st.db
        .admin_update_email(&user.username, &email)
        .await
        .map_err(|e| api_err(StatusCode::INTERNAL_SERVER_ERROR, e.to_string()))?;
    Ok(Json(json!({ "ok": true, "email": email })))
}

async fn api_send_password_reset(
    State(st): State<Arc<AppState>>,
    Json(req): Json<SendResetCodeReq>,
) -> Result<Json<Value>, (StatusCode, Json<Value>)> {
    let Some(cfg) = load_resend_config() else {
        return Err(api_err(
            StatusCode::SERVICE_UNAVAILABLE,
            "邮件重置密码暂未启用（请配置 LAIN_RESEND_API_KEY 与 LAIN_EMAIL_FROM）",
        ));
    };
    let email = req.email.trim().to_ascii_lowercase();
    if !is_valid_email(&email) {
        return Err(api_err(StatusCode::BAD_REQUEST, "请输入有效的邮箱地址"));
    }
    let Some(user) = st
        .db
        .find_user_by_email(&email)
        .await
        .map_err(|e| api_err(StatusCode::INTERNAL_SERVER_ERROR, e.to_string()))?
    else {
        // 防邮箱枚举：统一返回成功
        return Ok(Json(json!({ "ok": true, "message": "若该邮箱已绑定账号，重置验证码已发送" })));
    };
    let code = gen_code_8().map_err(|e| api_err(StatusCode::INTERNAL_SERVER_ERROR, e))?;
    let code_hash = hash_code(&st.license_secret, &format!("reset:{}", user.id), &code);
    st.db
        .store_email_code(user.id, &email, "reset_password", &code_hash)
        .await
        .map_err(|e| api_err(StatusCode::TOO_MANY_REQUESTS, e.to_string()))?;

    let to = email.clone();
    let subject = "Lain42 · 重置登录密码验证码".to_string();
    let text = format!(
        "你好 {}：\n\n你的 Lain42 密码重置验证码是：{}（15 分钟内有效）。\n如非本人操作请立即忽略。\n",
        user.username, code
    );
    tokio::task::spawn_blocking(move || send_via_resend(&cfg, &to, &subject, &text))
        .await
        .map_err(|_| api_err(StatusCode::INTERNAL_SERVER_ERROR, "邮件任务调度失败"))?
        .map_err(|e| api_err(StatusCode::SERVICE_UNAVAILABLE, e))?;

    Ok(Json(json!({ "ok": true, "message": "若该邮箱已绑定账号，重置验证码已发送" })))
}

async fn api_confirm_password_reset(
    State(st): State<Arc<AppState>>,
    Json(req): Json<ConfirmResetReq>,
) -> Result<Json<Value>, (StatusCode, Json<Value>)> {
    if req.new_password.len() < 8 {
        return Err(api_err(StatusCode::BAD_REQUEST, "新密码至少需要 8 位"));
    }
    let email = req.email.trim().to_ascii_lowercase();
    let Some(user) = st
        .db
        .find_user_by_email(&email)
        .await
        .map_err(|e| api_err(StatusCode::INTERNAL_SERVER_ERROR, e.to_string()))?
    else {
        return Err(api_err(StatusCode::BAD_REQUEST, "验证码无效或已过期"));
    };
    let code_hash = hash_code(&st.license_secret, &format!("reset:{}", user.id), &req.code);
    st.db
        .verify_email_code(user.id, "reset_password", &code_hash)
        .await
        .map_err(|e| api_err(StatusCode::BAD_REQUEST, e.to_string()))?;
    let pw_hash = hash_password(&st.license_secret, &user.username, &req.new_password);
    st.db
        .admin_reset_password(&user.username, &pw_hash)
        .await
        .map_err(|e| api_err(StatusCode::INTERNAL_SERVER_ERROR, e.to_string()))?;
    Ok(Json(json!({ "ok": true, "username": user.username, "message": "密码已重置，请使用新密码登录" })))
}

async fn api_admin_broadcast(
    State(st): State<Arc<AppState>>,
    headers: HeaderMap,
    Json(req): Json<BroadcastReq>,
) -> Result<Json<Value>, (StatusCode, Json<Value>)> {
    check_admin_access(&st, &headers).map_err(|(s, m)| api_err(s, m))?;
    let Some(cfg) = load_resend_config() else {
        return Err(api_err(
            StatusCode::SERVICE_UNAVAILABLE,
            "邮件服务暂未启用（请配置 LAIN_RESEND_API_KEY 与 LAIN_EMAIL_FROM）",
        ));
    };
    let subject = req.subject.trim().to_string();
    let body = req.body.trim().to_string();
    if subject.is_empty() || body.is_empty() {
        return Err(api_err(StatusCode::BAD_REQUEST, "邮件标题与正文不能为空"));
    }
    let limit = req.limit.unwrap_or(50).min(200);
    let recipients = st
        .db
        .list_bound_emails(limit)
        .await
        .map_err(|e: DbError| api_err(StatusCode::INTERNAL_SERVER_ERROR, e.to_string()))?;

    let mut sent = 0usize;
    let mut failed = 0usize;
    for to in recipients {
        let c = cfg.clone();
        let s = subject.clone();
        let b = body.clone();
        let ok = tokio::task::spawn_blocking(move || send_via_resend(&c, &to, &s, &b))
            .await
            .ok()
            .and_then(|r| r.ok())
            .is_some();
        if ok {
            sent += 1;
        } else {
            failed += 1;
        }
    }
    Ok(Json(json!({ "ok": true, "sent": sent, "failed": failed })))
}
