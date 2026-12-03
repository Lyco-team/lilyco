use axum::{
    extract::FromRequestParts,
    http::{header::AUTHORIZATION, request::Parts},
};
use base64::Engine;
use hmac::{Hmac, Mac};
use sha2::Sha256;
use std::future::Future;

use crate::error::{ApiError, Result};

#[derive(Clone, Debug)]
pub struct CurrentUser {
    pub username: String,
}

impl FromRequestParts<crate::state::AppStateRef> for CurrentUser {
    type Rejection = ApiError;

    fn from_request_parts(
        parts: &mut Parts,
        state: &crate::state::AppStateRef,
    ) -> impl Future<Output = std::result::Result<Self, Self::Rejection>> + Send {
        let secret = state.config.auth_secret.clone();
        let legacy_secret = state.config.jwt_secret.clone();
        let env = state.config.env.clone();
        let auth = parts
            .headers
            .get(AUTHORIZATION)
            .and_then(|v| v.to_str().ok())
            .unwrap_or("")
            .to_string();
        async move {
            let username = extract_username_str(&auth, &secret, &legacy_secret, &env)?;
            Ok(Self { username })
        }
    }
}

#[derive(Clone, Debug)]
pub struct PoolApiKey {
    pub pool_id: i64,
}

impl FromRequestParts<crate::state::AppStateRef> for PoolApiKey {
    type Rejection = ApiError;

    fn from_request_parts(
        parts: &mut Parts,
        state: &crate::state::AppStateRef,
    ) -> impl Future<Output = std::result::Result<Self, Self::Rejection>> + Send {
        let secret = state.config.auth_secret.clone();
        let legacy_secret = state.config.jwt_secret.clone();
        let env = state.config.env.clone();
        let conn = state.db.clone();
        let key_header = parts
            .headers
            .get("x-pool-api-key")
            .and_then(|v| v.to_str().ok())
            .unwrap_or("")
            .to_string();
        let bearer = parts
            .headers
            .get(AUTHORIZATION)
            .and_then(|v| v.to_str().ok())
            .unwrap_or("")
            .to_string();
        async move {
            let maybe_user = bearer
                .strip_prefix("Bearer ")
                .or_else(|| bearer.strip_prefix("bearer "))
                .and_then(|t| verify_any_token(&secret, &legacy_secret, &env, t));
            let pool_id = if let Some(username) = maybe_user {
                let (_, pool) = conn.ensure_user_and_pool(&username)?;
                pool.id
            } else {
                let token = if key_header.is_empty() {
                    bearer
                        .strip_prefix("Bearer ")
                        .or_else(|| bearer.strip_prefix("bearer "))
                } else {
                    Some(key_header.as_str())
                }
                .ok_or_else(|| ApiError::unauthorized("缺少 API Key 或登录凭证"))?;
                conn.resolve_api_key_pool(token, &secret)?
            };
            Ok(Self { pool_id })
        }
    }
}

fn extract_username_str(auth: &str, secret: &str, jwt_secret: &str, env: &str) -> Result<String> {
    let token = auth
        .strip_prefix("Bearer ")
        .or_else(|| auth.strip_prefix("bearer "))
        .ok_or_else(|| ApiError::unauthorized("请先登录网站账户"))?;
    verify_any_token(secret, jwt_secret, env, token)
        .ok_or_else(|| ApiError::unauthorized("登录凭证无效或已过期"))
}

pub fn verify_any_token(
    secret: &str,
    jwt_secret: &str,
    env: &str,
    token: &str,
) -> Option<String> {
    if env == "production" {
        verify_jwt(jwt_secret, token)
    } else {
        verify_token(secret, token).or_else(|| verify_jwt(jwt_secret, token))
    }
}
 
pub fn verify_token(secret: &str, token: &str) -> Option<String> {
    let (p_b64, sig_b64) = token.trim().split_once('.')?;
    let engine = base64::engine::general_purpose::URL_SAFE_NO_PAD;
    let payload = engine.decode(p_b64).ok()?;
    let sig = engine.decode(sig_b64).ok()?;
    let mut mac = <Hmac<Sha256> as Mac>::new_from_slice(secret.as_bytes()).ok()?;
    mac.update(&payload);
    mac.verify_slice(&sig).ok()?;
    let payload = String::from_utf8(payload).ok()?;
    payload
        .split_once('|')
        .map(|(username, _)| username.to_string())
}

fn verify_jwt(secret: &str, token: &str) -> Option<String> {
    let parts: Vec<&str> = token.trim().split('.').collect();
    if parts.len() != 3 || !jwt_secret_is_configured(secret) {
        return None;
    }
    let engine = base64::engine::general_purpose::URL_SAFE_NO_PAD;
    let mut mac = <Hmac<Sha256> as Mac>::new_from_slice(secret.as_bytes()).ok()?;
    mac.update(format!("{}.{}", parts[0], parts[1]).as_bytes());
    let expected = hex_encode(&mac.finalize().into_bytes());
    if !constant_time_eq(expected.as_bytes(), parts[2].as_bytes()) {
        return None;
    }
    let body = engine.decode(parts[1]).ok()?;
    let value: serde_json::Value = serde_json::from_slice(&body).ok()?;
    if let Some(exp) = value.get("exp").and_then(serde_json::Value::as_f64) {
        let now = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .ok()?
            .as_secs_f64();
        if exp < now {
            return None;
        }
    }
    if value.get("admin") == Some(&serde_json::Value::Bool(true)) || value.get("scope").is_some() {
        return None;
    }
    if let Some(name) = value.get("un").and_then(serde_json::Value::as_str) {
        if !name.is_empty() {
            return Some(name.to_string());
        }
    }
    value
        .get("username")
        .and_then(serde_json::Value::as_str)
        .filter(|s| !s.is_empty())
        .map(str::to_string)
}

fn jwt_secret_is_configured(secret: &str) -> bool {
    !secret.is_empty() && secret != "change-me"
}

fn hex_encode(bytes: &[u8]) -> String {
    const HEX: &[u8; 16] = b"0123456789abcdef";
    let mut out = String::with_capacity(bytes.len() * 2);
    for b in bytes {
        out.push(HEX[(b >> 4) as usize] as char);
        out.push(HEX[(b & 15) as usize] as char);
    }
    out
}

fn constant_time_eq(a: &[u8], b: &[u8]) -> bool {
    if a.len() != b.len() {
        return false;
    }
    let mut diff = 0u8;
    for (x, y) in a.iter().zip(b.iter()) {
        diff |= x ^ y;
    }
    diff == 0
}

pub fn verify_admin(headers: &axum::http::HeaderMap, admin_secret: &str) -> Result<()> {
    let got: Vec<&str> = headers
        .get("x-admin-secret")
        .and_then(|v| v.to_str().ok())
        .unwrap_or("")
        .split(',')
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .collect();
    if got
        .iter()
        .any(|candidate| constant_time_eq(candidate.as_bytes(), admin_secret.as_bytes()))
    {
        Ok(())
    } else {
        Err(ApiError::unauthorized("管理员凭证无效"))
    }
}

pub fn sign_token(secret: &str, username: &str, timestamp: i64) -> String {
    let payload = format!("{username}|{timestamp}");
    let engine = base64::engine::general_purpose::URL_SAFE_NO_PAD;
    let p = engine.encode(payload.as_bytes());
    let mut mac =
        <Hmac<Sha256> as Mac>::new_from_slice(secret.as_bytes()).expect("HMAC accepts any key");
    mac.update(payload.as_bytes());
    let sig = mac.finalize().into_bytes();
    format!("{}.{}", p, engine.encode(sig))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn token_roundtrip() {
        let token = sign_token("secret", "alice", 1);
        assert_eq!(verify_token("secret", &token).as_deref(), Some("alice"));
        assert_eq!(verify_token("other", &token), None);
    }

    #[test]
    fn jwt_roundtrip_and_rejects_privileged_tokens() {
        fn sign_jwt(secret: &str, body_json: &str) -> String {
            let engine = base64::engine::general_purpose::URL_SAFE_NO_PAD;
            let header = engine.encode(br#"{"alg":"HS256","typ":"JWT"}"#);
            let payload = engine.encode(body_json.as_bytes());
            let mut mac = <Hmac<Sha256> as Mac>::new_from_slice(secret.as_bytes()).expect("HMAC");
            mac.update(format!("{header}.{payload}").as_bytes());
            format!(
                "{header}.{payload}.{}",
                hex_encode(&mac.finalize().into_bytes())
            )
        }

        let user = sign_jwt("billing-secret", r#"{"un":"alice","exp":9999999999}"#);
        assert_eq!(
            verify_jwt("billing-secret", &user).as_deref(),
            Some("alice")
        );
        assert_eq!(verify_jwt("wrong-secret", &user), None);

        let expired = sign_jwt("billing-secret", r#"{"un":"alice","exp":1}"#);
        assert_eq!(verify_jwt("billing-secret", &expired), None);

        let scoped = sign_jwt(
            "billing-secret",
            r#"{"un":"alice","scope":"admin","exp":9999999999}"#,
        );
        assert_eq!(verify_jwt("billing-secret", &scoped), None);

        assert_eq!(
            verify_any_token("legacy", "billing-secret", "dev", &user).as_deref(),
            Some("alice")
        );
        assert_eq!(
            verify_any_token("legacy", "billing-secret", "production", &user).as_deref(),
            Some("alice")
        );
        let dev_token = sign_token("legacy", "bob", 1);
        assert_eq!(
            verify_any_token("legacy", "billing-secret", "dev", &dev_token).as_deref(),
            Some("bob")
        );
        assert_eq!(
            verify_any_token("legacy", "billing-secret", "production", &dev_token),
            None
        );
    }
}
