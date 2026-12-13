//! 账号体系：注册挑战、注册、登录、`GET /me`。
//!
use axum::Json;
use axum::extract::State;
use axum::http::HeaderMap;
use axum::http::StatusCode;
use serde_json::Value;
use serde_json::json;
use std::sync::Arc;
use crate::routes::AppState;

use super::*;

#[derive(Deserialize)]
pub(crate) struct AuthReq {
    username: String,
    password: String,
    #[serde(default)]
    email: String,
    /// 注册时若带上邮箱验证码，则注册即完成邮箱验证
    #[serde(default)]
    code: String,
}

#[derive(Deserialize)]
pub(crate) struct EmailCodeReq {
    #[serde(default)]
    email: String,
    #[serde(default)]
    purpose: String,
}

#[derive(Deserialize)]
pub(crate) struct VerifyEmailReq {
    #[serde(default)]
    code: String,
    /// 留空表示验证当前绑定邮箱；填写则改绑到该邮箱
    #[serde(default)]
    email: String,
}

#[derive(Deserialize)]
pub(crate) struct PasswordResetReq {
    #[serde(default)]
    email: String,
    #[serde(default)]
    code: String,
    #[serde(default)]
    new_password: String,
}

pub(crate) async fn register_challenge(State(st): State<Arc<AppState>>) -> Json<Value> {
    let now = lilyco_license::current_unix_secs();
    let chl = sign_token(&st.license_secret, &format!("chl|{now}"));
    Json(json!({ "ok": true, "challenge": chl }))
}

pub(crate) async fn register(
    State(st): State<Arc<AppState>>,
    Json(req): Json<AuthReq>,
) -> Result<Json<Value>, (StatusCode, Json<Value>)> {
    let username = req.username.trim();
    if username.len() < 3
        || username.len() > 24
        || !username
            .chars()
            .all(|c| c.is_ascii_alphanumeric() || c == '_')
    {
        return Err(err(
            StatusCode::BAD_REQUEST,
            "用户名需为 3-24 位字母、数字或下划线",
        ));
    }
    if crate::admin_routes::is_admin_name(username) {
        return Err(err(StatusCode::BAD_REQUEST, "该用户名不可注册"));
    }
    if req.password.len() < 8 {
        return Err(err(StatusCode::BAD_REQUEST, "密码至少需要 8 位"));
    }
    let email = if req.email.trim().is_empty() {
        String::new()
    } else {
        normalize_email(&req.email).map_err(|e| err(StatusCode::BAD_REQUEST, e))?
    };
    let mut email_verified = false;
    if !email.is_empty() && !req.code.trim().is_empty() {
        consume_code(&st, &email, "register", &req.code).await?;
        email_verified = true;
    }
    let pw_hash = hash_password(&st.license_secret, username, &req.password);
    let user = st
        .db
        .studio_register(username, &pw_hash, &email)
        .await
        .map_err(|e| err(StatusCode::BAD_REQUEST, e.to_string()))?;
    if email_verified {
        let _ = st.db.studio_set_email_verified(username, true).await;
    }
    if !email.is_empty() {
        let (subject, html, text) = welcome_mail(&user.username);
        spawn_send(Mailer::load(&st), email.clone(), subject, html, text);
    }
    let now = lilyco_license::current_unix_secs();
    let token = sign_token(&st.license_secret, &format!("{}|{now}", user.username));
    Ok(Json(json!({
        "ok": true,
        "account_id": user.id,
        "username": user.username,
        "email": email,
        "email_verified": email_verified,
        "token": token
    })))
}

pub(crate) async fn login(
    State(st): State<Arc<AppState>>,
    Json(req): Json<AuthReq>,
) -> Result<Json<Value>, (StatusCode, Json<Value>)> {
    let identifier = req.username.trim();
    // 登录标识支持用户名或已绑定邮箱；邮箱匹配不区分大小写。
    let username = if identifier.contains('@') {
        st.db
            .studio_username_by_email(identifier)
            .await
            .ok()
            .flatten()
            .unwrap_or_else(|| identifier.to_string())
    } else {
        identifier.to_string()
    };
    let pw_hash = hash_password(&st.license_secret, &username, &req.password);
    let user = st
        .db
        .studio_login(&username, &pw_hash, &req.password)
        .await
        .map_err(|e| err(StatusCode::UNAUTHORIZED, e.to_string()))?;
    let now = lilyco_license::current_unix_secs();
    let token = sign_token(&st.license_secret, &format!("{}|{now}", user.username));
    let admin_token = st.admin_secret.as_deref()
        .filter(|_| crate::admin_routes::is_admin_name(&user.username))
        .map(|secret| sign_token(secret, &format!("admin|{}|{now}", user.username)));
    Ok(Json(json!({
        "ok": true,
        "account_id": user.id,
        "username": user.username,
        "token": token,
        "admin_token": admin_token
    })))
}

pub(crate) async fn get_me(
    State(st): State<Arc<AppState>>,
    headers: HeaderMap,
) -> Result<Json<Value>, (StatusCode, Json<Value>)> {
    let username = extract_username(&headers, &st.license_secret)?;
    let mut me = st
        .db
        .studio_get_me(&username)
        .await
        .map_err(|e| err(StatusCode::UNAUTHORIZED, e.to_string()))?;
    me["is_admin"] = json!(admin_session_username(&st, &headers).as_deref() == Some(&username));
    if let Ok(Some((email, verified))) = st.db.studio_email_of(&username).await {
        me["email"] = json!(email);
        me["email_verified"] = json!(verified);
    }
    Ok(Json(me))
}


// =========================================================================
// 邮箱系统：验证码下发 / 邮箱验证与改绑 / 邮箱找回密码
// =========================================================================

fn parse_purpose(raw: &str) -> Result<&'static str, (StatusCode, Json<Value>)> {
    match raw.trim() {
        "register" => Ok("register"),
        "verify" => Ok("verify"),
        "reset" => Ok("reset"),
        "" => Ok("register"),
        _ => Err(err(StatusCode::BAD_REQUEST, "purpose 仅支持 register/verify/reset")),
    }
}

pub(crate) async fn send_email_code(
    State(st): State<Arc<AppState>>,
    headers: HeaderMap,
    Json(req): Json<EmailCodeReq>,
) -> Result<Json<Value>, (StatusCode, Json<Value>)> {
    let purpose = parse_purpose(&req.purpose)?;
    let email = if purpose == "verify" {
        // 必须登录；body 带 email 表示改绑到新邮箱，留空表示验证当前邮箱
        let username = extract_username(&headers, &st.license_secret)?;
        let (current, _) = st
            .db
            .studio_email_of(&username)
            .await
            .map_err(|e| err(StatusCode::INTERNAL_SERVER_ERROR, e.to_string()))?
            .ok_or_else(|| err(StatusCode::NOT_FOUND, "账号不存在"))?;
        let target = req.email.trim();
        if target.is_empty() {
            if current.is_empty() {
                return Err(err(StatusCode::BAD_REQUEST, "账号尚未绑定邮箱，请填写要绑定的邮箱"));
            }
            current
        } else {
            let target = normalize_email(target).map_err(|e| err(StatusCode::BAD_REQUEST, e))?;
            if target != current {
                if let Some(owner) = st
                    .db
                    .studio_username_by_email(&target)
                    .await
                    .map_err(|e| err(StatusCode::INTERNAL_SERVER_ERROR, e.to_string()))?
                {
                    if owner != username {
                        return Err(err(StatusCode::BAD_REQUEST, "该邮箱已被其他账号绑定"));
                    }
                }
            }
            target
        }
    } else {
        normalize_email(&req.email).map_err(|e| err(StatusCode::BAD_REQUEST, e))?
    };

    if purpose == "reset" {
        // 防邮箱枚举：账号不存在也返回同样的成功口径，只是不发信
        let exists = st
            .db
            .studio_username_by_email(&email)
            .await
            .map_err(|e| err(StatusCode::INTERNAL_SERVER_ERROR, e.to_string()))?
            .is_some();
        if exists {
            let _ = issue_code(&st, &email, purpose).await?;
        }
        return Ok(Json(json!({
            "ok": true,
            "email": email,
            "purpose": purpose,
            "message": "若该邮箱已注册，验证码将在 1 分钟内送达"
        })));
    }

    let delivered = issue_code(&st, &email, purpose).await?;
    Ok(Json(json!({
        "ok": true,
        "email": email,
        "purpose": purpose,
        "delivered": delivered,
        "expires_in": CODE_TTL_SECS,
        "message": if delivered {
            "验证码已发送，请查收邮箱"
        } else {
            "验证码已生成：发信通道未配置，请查看服务端日志"
        }
    })))
}

pub(crate) async fn verify_email(
    State(st): State<Arc<AppState>>,
    headers: HeaderMap,
    Json(req): Json<VerifyEmailReq>,
) -> Result<Json<Value>, (StatusCode, Json<Value>)> {
    let username = extract_username(&headers, &st.license_secret)?;
    let bind = req.email.trim();
    let email = if bind.is_empty() {
        let (email, _) = st
            .db
            .studio_email_of(&username)
            .await
            .map_err(|e| err(StatusCode::INTERNAL_SERVER_ERROR, e.to_string()))?
            .ok_or_else(|| err(StatusCode::NOT_FOUND, "账号不存在"))?;
        if email.is_empty() {
            return Err(err(StatusCode::BAD_REQUEST, "账号尚未绑定邮箱"));
        }
        email
    } else {
        normalize_email(bind).map_err(|e| err(StatusCode::BAD_REQUEST, e))?
    };
    consume_code(&st, &email, "verify", &req.code).await?;
    st.db
        .studio_set_email(&username, &email, true)
        .await
        .map_err(|e| err(StatusCode::INTERNAL_SERVER_ERROR, e.to_string()))?;
    Ok(Json(json!({
        "ok": true,
        "username": username,
        "email": email,
        "email_verified": true
    })))
}

pub(crate) async fn reset_password(
    State(st): State<Arc<AppState>>,
    Json(req): Json<PasswordResetReq>,
) -> Result<Json<Value>, (StatusCode, Json<Value>)> {
    let email = normalize_email(&req.email).map_err(|e| err(StatusCode::BAD_REQUEST, e))?;
    if req.new_password.len() < 8 {
        return Err(err(StatusCode::BAD_REQUEST, "新密码至少需要 8 位"));
    }
    let username = st
        .db
        .studio_username_by_email(&email)
        .await
        .map_err(|e| err(StatusCode::INTERNAL_SERVER_ERROR, e.to_string()))?;
    let Some(username) = username else {
        // 同样不暴露账号是否存在
        return Ok(Json(json!({
            "ok": true,
            "message": "若该邮箱已注册，密码已重置，请用新密码登录"
        })));
    };
    consume_code(&st, &email, "reset", &req.code).await?;
    let pw_hash = hash_password(&st.license_secret, &username, &req.new_password);
    st.db
        .studio_set_password_hash(&username, &pw_hash)
        .await
        .map_err(|e| err(StatusCode::INTERNAL_SERVER_ERROR, e.to_string()))?;
    Ok(Json(json!({
        "ok": true,
        "username": username,
        "message": "密码已重置，请用新密码登录"
    })))
}

pub(crate) async fn resend_register_code(
    State(st): State<Arc<AppState>>,
    Json(req): Json<EmailCodeReq>,
) -> Result<Json<Value>, (StatusCode, Json<Value>)> {
    let email = normalize_email(&req.email).map_err(|e| err(StatusCode::BAD_REQUEST, e))?;
    let delivered = issue_code(&st, &email, "register").await?;
    Ok(Json(json!({
        "ok": true,
        "email": email,
        "delivered": delivered,
        "expires_in": CODE_TTL_SECS
    })))
}
