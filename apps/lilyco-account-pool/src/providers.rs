use std::io::{Read, Write};
use std::net::TcpStream;
use std::time::Duration;

use serde_json::{json, Value};

use crate::config::Config;
use crate::crypto::decrypt;
use crate::db::{AccountWithSecret, PoolDb};
use crate::error::{ApiError, Result};

#[derive(Clone, Debug)]
pub struct BuddyConfig {
    pub base_url: String,
}

impl BuddyConfig {
    pub fn from_env() -> Self {
        Self {
            base_url: std::env::var("LILYCO_POOL_BUDDY_BASE_URL")
                .unwrap_or_else(|_| "http://127.0.0.1:57890".into()),
        }
    }
}

#[derive(Clone, Debug)]
pub struct CheckinResult {
    pub status: String,
    pub message: String,
    pub detail: Option<Value>,
}

pub fn checkin_account(
    db: &PoolDb,
    config: &Config,
    buddy: &BuddyConfig,
    account: &AccountWithSecret,
    dry_run: bool,
) -> Result<CheckinResult> {
    let secret = decrypt(
        &account.secret_ciphertext,
        &account.nonce,
        &config.encryption_key,
    )?;
    if dry_run {
        return Ok(CheckinResult {
            status: "dry_run".into(),
            message: "凭证可解密，未执行外部签到".into(),
            detail: None,
        });
    }
    let payload = parse_credential(&secret)?;
    let result = match account.account.provider.as_str() {
        "workbuddy" => workbuddy_checkin(buddy, &payload),
        "qoder" => qoder_checkin(buddy, &payload),
        "trae" => trae_checkin(buddy, &payload),
        other => Err(ApiError::bad_request(format!("不支持的 provider: {other}"))),
    };
    if let Ok(ref r) = result {
        let _ = db.mark_account_checkin(
            account.account.pool_id,
            account.account.id,
            if r.status == "dry_run" {
                "active"
            } else {
                &r.status
            },
            &r.message,
        );
    }
    result
}

fn parse_credential(secret: &[u8]) -> Result<Value> {
    let text = std::str::from_utf8(secret).map_err(|_| ApiError::bad_request("凭证不是 UTF-8"))?;
    if let Ok(v) = serde_json::from_str::<Value>(text) {
        return Ok(v);
    }
    Ok(json!({ "kind": "passthrough", "value": text }))
}

fn str_field<'a>(v: &'a Value, key: &str) -> Option<&'a str> {
    v.get(key).and_then(Value::as_str).filter(|s| !s.is_empty())
}

fn workbuddy_checkin(buddy: &BuddyConfig, cred: &Value) -> Result<CheckinResult> {
    let scope = str_field(cred, "scope").unwrap_or("wb-cn");
    if !matches!(scope, "wb-cn" | "wb-global") {
        return Err(ApiError::bad_request(format!(
            "无效的 WorkBuddy scope: {scope}"
        )));
    }
    let cookie_kind = str_field(cred, "kind") == Some("cookie");
    let text = if cookie_kind {
        str_field(cred, "cookie")
            .or_else(|| str_field(cred, "text"))
            .or_else(|| str_field(cred, "value"))
    } else {
        str_field(cred, "text").or_else(|| str_field(cred, "value"))
    }
    .ok_or_else(|| ApiError::bad_request("WorkBuddy 凭证缺少 text/value/cookie"))?;
    let account_id = if cookie_kind {
        let import = buddy_call(
            buddy,
            "accounts_paste_credential",
            json!({ "scope": scope, "text": text }),
        )?;
        import
            .get("account")
            .and_then(|a| a.get("id"))
            .and_then(Value::as_str)
            .or_else(|| import.get("accountId").and_then(Value::as_str))
            .or_else(|| str_field(&import, "id"))
            .map(str::to_string)
    } else {
        str_field(cred, "accountId").map(str::to_string)
    };
    if account_id.is_none() {
        return Err(ApiError::bad_request(
            "WorkBuddy 签到缺少 accountId，请用 cookie 凭证或显式提供 accountId",
        ));
    }
    let checkin = buddy_call(
        buddy,
        "checkin",
        json!({
            "accountId": account_id,
            "region": str_field(cred, "region").unwrap_or("cn")
        }),
    )?;
    Ok(CheckinResult {
        status: "ok".into(),
        message: "WorkBuddy 签到已提交".into(),
        detail: Some(json!({ "checkin": checkin.get("message").or_else(|| checkin.get("msg")).or_else(|| checkin.get("success")) })),
    })
}

fn qoder_checkin(buddy: &BuddyConfig, cred: &Value) -> Result<CheckinResult> {
    let scope = str_field(cred, "scope").unwrap_or("qoder-cn");
    if !matches!(scope, "qoder-cn" | "qoder-global") {
        return Err(ApiError::bad_request(format!(
            "无效的 Qoder scope: {scope}"
        )));
    }
    let pat = str_field(cred, "pat")
        .or_else(|| str_field(cred, "value"))
        .ok_or_else(|| ApiError::bad_request("Qoder 凭证缺少 pat/value"))?;
    let import = buddy_call(
        buddy,
        "qoder_import_pat",
        json!({ "scope": scope, "pat": pat, "nickname": null }),
    )?;
    let uid = import
        .get("uid")
        .and_then(Value::as_str)
        .or_else(|| {
            import
                .get("account")
                .and_then(|a| a.get("uid"))
                .and_then(Value::as_str)
        })
        .or_else(|| str_field(&import, "id"))
        .map(str::to_string);
    let claim = buddy_call(
        buddy,
        "qoder_checkin_claim",
        json!({ "scope": scope, "uid": uid }),
    )?;
    Ok(CheckinResult {
        status: "ok".into(),
        message: "Qoder 签到已提交".into(),
        detail: Some(json!({ "claim": claim.get("message").or_else(|| claim.get("msg")).or_else(|| claim.get("success")) })),
    })
}

fn trae_checkin(buddy: &BuddyConfig, cred: &Value) -> Result<CheckinResult> {
    let name = str_field(cred, "name")
        .or_else(|| str_field(cred, "label"))
        .ok_or_else(|| ApiError::bad_request("Trae 凭证缺少 name/label"))?;
    let jwt = str_field(cred, "jwt")
        .or_else(|| str_field(cred, "value"))
        .ok_or_else(|| ApiError::bad_request("Trae 凭证缺少 jwt/value"))?;
    let variant = str_field(cred, "variant");
    let add = buddy_call(
        buddy,
        "trae_add_account",
        json!({
            "name": name,
            "jwt": jwt,
            "groupId": null,
            "variant": variant
        }),
    )?;
    let user_id = str_field(&add, "userId").or_else(|| str_field(&add, "id"));
    let checkin = buddy_call(
        buddy,
        "trae_checkin",
        json!({
            "options": {
                "userId": user_id,
                "variant": variant
            }
        }),
    )?;
    Ok(CheckinResult {
        status: "ok".into(),
        message: "Trae 签到已提交".into(),
        detail: Some(json!({ "checkin": checkin.get("message").or_else(|| checkin.get("msg")).or_else(|| checkin.get("success")) })),
    })
}

fn endpoint(action: &str) -> Result<(&'static str, &'static str)> {
    Ok(match action {
        "accounts_paste_credential" => ("POST", "/api/accounts/paste-credential"),
        "checkin" => ("POST", "/api/checkin"),
        "qoder_import_pat" => ("POST", "/api/qoder/accounts/import-pat"),
        "qoder_checkin_claim" => ("POST", "/api/qoder/checkin/claim"),
        "trae_add_account" => ("POST", "/api/trae/accounts/add"),
        "trae_checkin" => ("POST", "/api/trae/checkin"),
        other => {
            return Err(ApiError::internal(format!(
                "不支持的 Buddy action: {other}"
            )))
        }
    })
}

pub fn buddy_call(buddy: &BuddyConfig, action: &str, params: Value) -> Result<Value> {
    let (method, path) = endpoint(action)?;
    let base = if buddy.base_url.is_empty() {
        "http://127.0.0.1:57890"
    } else {
        &buddy.base_url
    };
    let base = base.trim_end_matches('/');
    let rest = base
        .strip_prefix("http://")
        .or_else(|| base.strip_prefix("https://"))
        .ok_or_else(|| ApiError::internal("Buddy base_url 必须是 http(s)"))?;
    let authority = rest.split('/').next().unwrap_or("127.0.0.1:57890");
    let host_port = if authority.contains(':') {
        authority.to_string()
    } else {
        format!("{authority}:80")
    };
    let body = serde_json::to_string(&params).map_err(|e| ApiError::internal(e.to_string()))?;
    let request = format!(
        "{method} {path} HTTP/1.1\r\nHost: {authority}\r\nContent-Type: application/json\r\nContent-Length: {}\r\nConnection: close\r\nAccept: application/json\r\n\r\n{body}",
        body.len()
    );
    let mut stream = TcpStream::connect(&host_port)
        .map_err(|e| ApiError::internal(format!("连接 Buddy Switch 失败: {e}")))?;
    let _ = stream.set_read_timeout(Some(Duration::from_secs(60)));
    let _ = stream.set_write_timeout(Some(Duration::from_secs(10)));
    stream
        .write_all(request.as_bytes())
        .map_err(|e| ApiError::internal(e.to_string()))?;
    let mut raw = Vec::with_capacity(16 * 1024);
    stream
        .read_to_end(&mut raw)
        .map_err(|e| ApiError::internal(e.to_string()))?;
    let sep = raw
        .windows(4)
        .position(|w| w == b"\r\n\r\n")
        .ok_or_else(|| ApiError::internal("Buddy Switch 响应格式无效"))?;
    let head = String::from_utf8_lossy(&raw[..sep]);
    let status_code = head
        .lines()
        .next()
        .and_then(|l| l.split_whitespace().nth(1))
        .and_then(|s| s.parse::<u16>().ok())
        .unwrap_or(502);
    let body_bytes = &raw[sep + 4..];
    if !(200..300).contains(&status_code) {
        return Err(ApiError::internal(format!(
            "Buddy Switch {action} HTTP {status_code}"
        )));
    }
    let value: Value = serde_json::from_slice(body_bytes)
        .map_err(|e| ApiError::internal(format!("Buddy Switch {action} JSON 无效: {e}")))?;
    if value.get("ok") == Some(&Value::Bool(false)) {
        let msg = value
            .get("message")
            .or_else(|| value.get("error"))
            .map(Value::to_string)
            .unwrap_or_else(|| "未知错误".into());
        return Err(ApiError::internal(format!(
            "Buddy Switch {action} 失败: {msg}"
        )));
    }
    Ok(value)
}
