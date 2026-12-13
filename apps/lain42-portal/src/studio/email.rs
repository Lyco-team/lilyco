//! 邮箱系统：Resend 发信通道、验证码签发与校验、站内邮件模板。
//!
//! 配置读取顺序（前者优先）：
//! 1. 环境变量 `RESEND_API_KEY` / `MAIL_FROM` / `MAIL_REPLY_TO` / `MAIL_SITE`；
//! 2. **多站点共享配置**：`$LILYCO_MAIL_CONFIG` → `/etc/lilyco/mail.json` →
//!    `~/.config/lilyco-mail/mail.json`（谁存在读谁，全站共用一份 Resend 密钥）；
//! 3. `{pay_config_dir}/resend.json`（单站点老口径，保持兼容）。
//!
//! 通道二选一：`provider = "resend"`（直连 Resend API）或 `provider = "cloudflare"`
//! （走自建 `mail-gw` 网关，HMAC 鉴权，凭据是共享网关密钥而非 Resend Key）。
//!
//! 共享配置长这样，`sites` 让每个站点用不同署名/回复地址，但共用同一把密钥：
//!
//! ```json
//! {
//!   "provider": "resend",
//!   "api_key": "re_xxx",
//!   "base_url": "https://api.resend.com/emails",
//!   "default_from": "no-reply@mail.lilyco42.top",
//!   "sites": {
//!     "lain42.top": { "from_name": "lain42", "from": "no-reply@mail.lilyco42.top",
//!                     "reply_to": "support@lilyco42.top" },
//!     "moji":       { "from_name": "墨页", "from": "no-reply@mail.lilyco42.top" },
//!     "*":          { "from_name": "lilyco42", "from": "no-reply@mail.lilyco42.top" }
//!   }
//! }
//! ```
//!
//! `mail.lilyco42.top` 已在 Resend 完成验证（`feedback-smtp…amazonses` MX、
//! `include:amazonses.com` SPF、`resend._domainkey.mail` DKIM），任何站点都能
//! 直接用它当发件域名而无需各自再加 DNS 记录。
//! ```

use axum::Json;
use axum::extract::State;
use std::sync::Arc;
use crate::routes::AppState;

use super::*;

pub(crate) const CODE_TTL_SECS: i64 = 10 * 60;
pub(crate) const CODE_RESEND_COOLDOWN_SECS: i64 = 60;
const MAX_ATTEMPTS: i64 = 5;

#[derive(Clone, Debug)]
pub(crate) struct Mailer {
    pub api_key: String,
    pub from: String,
    pub reply_to: String,
    pub base_url: String,
    /// 发信通道名（目前只有 `resend`，后续可加 smtp / cloudflare-email）。
    pub provider: String,
    /// 配置来源，便于 `/studio/api/email/status` 排查到底读到了哪份文件。
    pub source: String,
    /// 命中的站点键（`MAIL_SITE`，缺省 `lain42.top`）。
    pub site: String,
}

/// `GET /studio/api/email/status`：只暴露"是否可用 + 从哪读的 + 用谁当发件人"，
/// 绝不回显 API Key，供运维/多站点接入自查。
pub(crate) async fn email_status(State(st): State<Arc<AppState>>) -> Json<Value> {
    let shared = Mailer::shared_config_path()
        .map(|p| p.display().to_string())
        .unwrap_or_default();
    match Mailer::load(&st) {
        Some(m) => Json(json!({
            "ok": true,
            "configured": m.key_ok(),
            "key_ok": m.key_ok(),
            "provider": m.provider,
            "from": m.from,
            "reply_to": m.reply_to,
            "site": m.site,
            "source": m.source,
            "shared_config": shared,
        })),
        None => Json(json!({
            "ok": true,
            "configured": false,
            "site": Mailer::current_site(),
            "shared_config": shared,
            "hint": "设置 RESEND_API_KEY，或把 {\"api_key\":\"re_...\"} 写进共享配置路径",
        })),
    }
}

impl Mailer {
    /// 共享配置的候选路径（按顺序取第一个存在的）。
    pub(crate) fn shared_config_path() -> Option<std::path::PathBuf> {
        if let Ok(p) = std::env::var("LILYCO_MAIL_CONFIG") {
            let p = p.trim().to_string();
            if !p.is_empty() {
                let path = std::path::PathBuf::from(&p);
                return Some(path);
            }
        }
        for candidate in ["/etc/lilyco/mail.json"] {
            let path = std::path::PathBuf::from(candidate);
            if path.is_file() {
                return Some(path);
            }
        }
        let home = std::env::var("HOME").ok()?;
        let path = std::path::PathBuf::from(home).join(".config/lilyco-mail/mail.json");
        path.is_file().then_some(path)
    }

    fn current_site() -> String {
        std::env::var("MAIL_SITE")
            .ok()
            .map(|s| s.trim().to_string())
            .filter(|s| !s.is_empty())
            .unwrap_or_else(|| "lain42.top".to_string())
    }

    /// 密钥是否像是真的（占位/过短的 key 视为不可用，避免把占位符当真发信）。
    pub(crate) fn key_ok(&self) -> bool {
        let k = self.api_key.trim();
        k.len() >= 16 && !k.to_ascii_uppercase().contains("PLACEHOLDER") && !k.contains("xxxx")
    }

    /// 把 `from_name` + `from` 组装成 `名称 <地址>`；`from` 已是完整形态时原样保留。
    fn compose_from(name: &str, addr: &str) -> String {
        let addr = addr.trim();
        let name = name.trim();
        if addr.is_empty() {
            return String::new();
        }
        if name.is_empty() || addr.contains('<') {
            addr.to_string()
        } else {
            format!("{name} <{addr}>")
        }
    }

    fn from_env() -> Option<Mailer> {
        let api_key = std::env::var("RESEND_API_KEY")
            .ok()
            .map(|k| k.trim().to_string())
            .filter(|k| !k.is_empty())?;
        Some(Mailer {
            api_key,
            from: std::env::var("MAIL_FROM")
                .unwrap_or_else(|_| "lain42 <no-reply@mail.lilyco42.top>".to_string()),
            reply_to: std::env::var("MAIL_REPLY_TO").unwrap_or_default(),
            base_url: "https://api.resend.com/emails".to_string(),
            provider: "resend".to_string(),
            source: "env".to_string(),
            site: Mailer::current_site(),
        })
    }

    fn from_shared(path: &std::path::Path) -> Option<Mailer> {
        let raw = std::fs::read_to_string(path).ok()?;
        let v: Value = serde_json::from_str(&raw).ok()?;
        let provider = v
            .get("provider")
            .and_then(Value::as_str)
            .unwrap_or("resend")
            .to_string();
        let api_key = v
            .get("api_key")
            .and_then(Value::as_str)
            .or_else(|| v.get("resend").and_then(|r| r.get("api_key")).and_then(Value::as_str))?
            .trim()
            .to_string();
        if api_key.is_empty() {
            return None;
        }
        let base_url = v
            .get("base_url")
            .and_then(Value::as_str)
            .unwrap_or("https://api.resend.com/emails")
            .to_string();
        let site = Mailer::current_site();
        let sites = v.get("sites");
        let pick = |key: &str| -> Option<&Value> {
            sites.and_then(|s| s.get(key)).filter(|e| e.is_object())
        };
        let entry = pick(&site).or_else(|| pick("*")).unwrap_or(&Value::Null);
        let default_from = v
            .get("default_from")
            .and_then(Value::as_str)
            .or_else(|| v.get("from").and_then(Value::as_str))
            .unwrap_or("no-reply@mail.lilyco42.top");
        let addr = entry
            .get("from")
            .and_then(Value::as_str)
            .unwrap_or(default_from);
        let name = entry.get("from_name").and_then(Value::as_str).unwrap_or("");
        let from = Mailer::compose_from(name, addr);
        let reply_to = entry
            .get("reply_to")
            .and_then(Value::as_str)
            .or_else(|| v.get("default_reply_to").and_then(Value::as_str))
            .unwrap_or("")
            .to_string();
        Some(Mailer {
            api_key,
            from,
            reply_to,
            base_url,
            provider,
            source: format!("shared:{}", path.display()),
            site,
        })
    }

    fn from_pay_config(st: &AppState) -> Option<Mailer> {
        let dir = st.pay_config_dir.as_deref()?;
        let path = std::path::PathBuf::from(dir).join("resend.json");
        let raw = std::fs::read_to_string(&path).ok()?;
        let v: Value = serde_json::from_str(&raw).ok()?;
        let api_key = v.get("api_key").and_then(Value::as_str)?.trim().to_string();
        if api_key.is_empty() {
            return None;
        }
        Some(Mailer {
            api_key,
            from: v
                .get("from")
                .and_then(Value::as_str)
                .unwrap_or("lain42 <no-reply@mail.lilyco42.top>")
                .to_string(),
            reply_to: v
                .get("reply_to")
                .and_then(Value::as_str)
                .unwrap_or("")
                .to_string(),
            base_url: v
                .get("base_url")
                .and_then(Value::as_str)
                .unwrap_or("https://api.resend.com/emails")
                .to_string(),
            provider: "resend".to_string(),
            source: format!("paycfg:{}", path.display()),
            site: Mailer::current_site(),
        })
    }

    /// 环境变量 → 多站点共享配置 → 单站点 `resend.json`，都缺则返回 `None`（降级为只打日志）。
    pub(crate) fn load(st: &AppState) -> Option<Mailer> {
        Mailer::from_env()
            .or_else(|| Mailer::shared_config_path().and_then(|p| Mailer::from_shared(&p)))
            .or_else(|| Mailer::from_pay_config(st))
    }


    /// 同步发信（在 `spawn_blocking` 中调用），返回通道侧的邮件 ID。
    pub(crate) fn send(&self, to: &str, subject: &str, html: &str, text: &str) -> Result<String, String> {
        if self.provider == "cloudflare" {
            return self.send_via_gateway(to, subject, html, text);
        }
        if !self.key_ok() {
            return Err("发信密钥看起来是占位符或格式不对（需 re_ 开头的真实 Resend Key）".to_string());
        }
        let mut payload = json!({
            "from": self.from,
            "to": [to],
            "subject": subject,
            "html": html,
            "text": text,
        });
        if !self.reply_to.is_empty() {
            payload["reply_to"] = json!(self.reply_to);
        }
        let mut resp = ureq::post(&self.base_url)
            .header("Authorization", &format!("Bearer {}", self.api_key))
            .header("Content-Type", "application/json")
            .send_json(payload)
            .map_err(|e| format!("Resend 请求失败: {e}"))?;
        let body: Value = resp
            .body_mut()
            .read_json()
            .map_err(|e| format!("Resend 响应解析失败: {e}"))?;
        match body.get("id").and_then(Value::as_str) {
            Some(id) => Ok(id.to_string()),
            None => Err(format!(
                "Resend 拒绝: {}",
                body.get("message")
                    .and_then(Value::as_str)
                    .unwrap_or("unknown")
            )),
        }
    }

    /// 走 `mail-gw` 网关（Cloudflare Email Sending）：请求体做 HMAC-SHA256 签名，
    /// 时间戳进 `x-lilyco-ts`，签名进 `x-lilyco-sig`，网关侧 5 分钟时间窗防重放。
    fn send_via_gateway(
        &self,
        to: &str,
        subject: &str,
        html: &str,
        text: &str,
    ) -> Result<String, String> {
        if !self.key_ok() {
            return Err("网关共享密钥缺失或过短（需 ≥16 字符）".to_string());
        }
        let mut payload = json!({
            "to": to,
            "subject": subject,
            "html": html,
            "text": text,
            "from": self.from,
        });
        if !self.reply_to.is_empty() {
            payload["reply_to"] = json!(self.reply_to);
        }
        // 签名必须覆盖"实际发出去的字节"，所以先序列化成字符串再签
        let body = serde_json::to_string(&payload).map_err(|e| format!("请求体序列化失败: {e}"))?;
        let ts = lilyco_license::current_unix_secs();
        let key = ring::hmac::Key::new(ring::hmac::HMAC_SHA256, self.api_key.as_bytes());
        let mac = ring::hmac::sign(&key, format!("{ts}.{body}").as_bytes());
        let sig = mac
            .as_ref()
            .iter()
            .map(|b| format!("{b:02x}"))
            .collect::<String>();
        let mut resp = ureq::post(&self.base_url)
            .header("Content-Type", "application/json")
            // 带 UA 是硬要求：dl.lilyco42.top 上的 WAF 规则会把 Python-urllib 这类
            // 空/脚本 UA 直接 403（error code: 1010）
            .header("User-Agent", "lain42-mailer/1.0")
            .header("x-lilyco-ts", &ts.to_string())
            .header("x-lilyco-sig", &sig)
            .send(&body)
            .map_err(|e| format!("mail-gw 请求失败: {e}"))?;
        let out: Value = resp
            .body_mut()
            .read_json()
            .map_err(|e| format!("mail-gw 响应解析失败: {e}"))?;
        if out.get("ok").and_then(Value::as_bool).unwrap_or(false) {
            return Ok(out
                .get("id")
                .and_then(Value::as_str)
                .unwrap_or("mail-gw:accepted")
                .to_string());
        }
        Err(format!(
            "mail-gw 拒绝: {}",
            out.get("error")
                .and_then(Value::as_str)
                .unwrap_or("unknown")
        ))
    }
}

/// 邮箱合法性粗校验（RFC 5322 太宽，这里只挡明显垃圾 + 长度上限）。
pub(crate) fn normalize_email(raw: &str) -> Result<String, String> {
    let email = raw.trim().to_ascii_lowercase();
    if email.len() < 6 || email.len() > 160 {
        return Err("邮箱长度不合法".into());
    }
    let (local, domain) = email.split_once('@').ok_or("邮箱格式不正确")?;
    if local.is_empty() || domain.is_empty() || !domain.contains('.') {
        return Err("邮箱格式不正确".into());
    }
    if domain.starts_with('.') || domain.ends_with('.') || domain.contains("..") {
        return Err("邮箱域名不合法".into());
    }
    Ok(email)
}

/// 生成 6 位数字验证码（ring 系统熵源）。
pub(crate) fn generate_code() -> String {
    use ring::rand::{SecureRandom, SystemRandom};
    let rng = SystemRandom::new();
    let mut buf = [0u8; 4];
    if rng.fill(&mut buf).is_err() {
        let fallback = lilyco_license::current_unix_secs() ^ 0x5eed;
        return format!("{:06}", fallback % 1_000_000);
    }
    let n = u32::from_le_bytes(buf) % 1_000_000;
    format!("{n:06}")
}

/// 验证码摘要：`HMAC(license_secret, "code|email|purpose|code")`，库里不存明文码。
pub(crate) fn hash_code(secret: &str, email: &str, purpose: &str, code: &str) -> String {
    sign_token(secret, &format!("code|{email}|{purpose}|{code}"))
}

pub(crate) fn code_matches(secret: &str, email: &str, purpose: &str, code: &str, stored: &str) -> bool {
    let expected = hash_code(secret, email, purpose, code);
    // 定长比较，避免时序侧信道
    if expected.len() != stored.len() {
        return false;
    }
    expected
        .bytes()
        .zip(stored.bytes())
        .fold(0u8, |acc, (a, b)| acc | (a ^ b))
        == 0
}

fn mail_shell(title: &str, body_html: &str) -> String {
    format!(
        r#"<!doctype html><html lang="zh-CN"><head><meta charset="utf-8">
<meta name="viewport" content="width=device-width,initial-scale=1">
<title>{title}</title></head>
<body style="margin:0;padding:32px 16px;background:#0b0d12;font-family:-apple-system,'Segoe UI','PingFang SC','Microsoft YaHei',sans-serif;">
<table role="presentation" width="100%" cellpadding="0" cellspacing="0" style="max-width:560px;margin:0 auto;background:#12141b;border:1px solid #22262f;border-radius:14px;">
<tr><td style="padding:28px 28px 8px;">
<div style="font-size:13px;letter-spacing:.14em;color:#7c8798;text-transform:uppercase;">LAIN42 · 云枢智创</div>
<div style="font-size:21px;font-weight:600;color:#eef2f8;margin-top:8px;">{title}</div>
</td></tr>
<tr><td style="padding:12px 28px 28px;color:#c3ccdb;font-size:14px;line-height:1.75;">{body_html}</td></tr>
<tr><td style="padding:0 28px 26px;color:#5f6b7c;font-size:12px;line-height:1.7;">
此邮件由系统自动发送，请勿直接回复。<br>若非本人操作，请忽略本邮件并尽快修改密码。
</td></tr>
</table></body></html>"#
    )
}

/// 验证码邮件（注册 / 改绑 / 找回密码共用）。
pub(crate) fn code_mail(purpose: &str, code: &str) -> (String, String, String) {
    let (subject, action) = match purpose {
        "register" => ("lain42 注册验证码", "注册账号"),
        "verify" => ("lain42 邮箱验证码", "验证邮箱"),
        "reset" => ("lain42 找回密码验证码", "重置密码"),
        _ => ("lain42 验证码", "完成操作"),
    };
    let html = mail_shell(
        subject,
        &format!(
            r#"<p style="margin:0 0 14px;">你正在{action}，验证码：</p>
<p style="margin:0 0 16px;font-size:32px;font-weight:700;letter-spacing:.28em;color:#4fd1c5;">{code}</p>
<p style="margin:0 0 8px;">验证码 10 分钟内有效，仅可使用一次。</p>
<p style="margin:0;color:#8b98aa;">为保障账号安全，请勿将验证码告知他人。</p>"#
        ),
    );
    let text = format!("lain42 · {action}\n验证码：{code}\n10 分钟内有效，仅可使用一次。");
    (subject.to_string(), html, text)
}

/// 注册欢迎信。
pub(crate) fn welcome_mail(username: &str) -> (String, String, String) {
    let html = mail_shell(
        "欢迎加入 lain42",
        &format!(
            r#"<p style="margin:0 0 14px;">账号 <strong style="color:#eef2f8;">{username}</strong> 已创建完成。</p>
<p style="margin:0 0 8px;">你现在可以使用积分购买权益、订阅代理分流、下载客户端，并随时在账号页查看订单与授权码。</p>
<p style="margin:0;color:#8b98aa;">如非本人注册，请立即联系我们。</p>"#
        ),
    );
    let text = format!("lain42 · 账号 {username} 已创建完成。");
    ("欢迎加入 lain42".to_string(), html, text)
}

/// 异步发信：不阻塞请求线程，也不因发信失败而回滚业务。
pub(crate) fn spawn_send(mailer: Option<Mailer>, to: String, subject: String, html: String, text: String) {
    let Some(mailer) = mailer else { return };
    tokio::task::spawn_blocking(move || {
        if let Err(e) = mailer.send(&to, &subject, &html, &text) {
            eprintln!("[email] 发送失败 to={to} subject={subject}: {e}");
        }
    });
}

/// 签发验证码：频控 → 生成 → 落库 → 发信。返回是否真的发出。
pub(crate) async fn issue_code(
    st: &AppState,
    email: &str,
    purpose: &str,
) -> Result<bool, (StatusCode, Json<Value>)> {
    let now = lilyco_license::current_unix_secs() as i64;
    if let Some(last) = st
        .db
        .email_last_issued_unix(email, purpose)
        .await
        .map_err(|e| err(StatusCode::INTERNAL_SERVER_ERROR, e.to_string()))?
    {
        let wait = CODE_RESEND_COOLDOWN_SECS - (now - last);
        if wait > 0 {
            return Err(err(
                StatusCode::TOO_MANY_REQUESTS,
                format!("发送过于频繁，请 {wait} 秒后再试"),
            ));
        }
    }
    // 占位/无效密钥等同于"未配置"，走日志降级，避免对外谎报 delivered
    let mailer = Mailer::load(st).filter(|m| m.key_ok());
    let code = generate_code();
    let hash = hash_code(&st.license_secret, email, purpose, &code);
    st.db
        .email_issue_code(email, purpose, &hash, now + CODE_TTL_SECS, now)
        .await
        .map_err(|e| err(StatusCode::INTERNAL_SERVER_ERROR, e.to_string()))?;
    let (subject, html, text) = code_mail(purpose, &code);
    let sent = mailer.is_some();
    spawn_send(mailer, email.to_string(), subject, html, text);
    if !sent {
        // 未配置发信通道时把验证码打到服务日志，便于自建部署联调
        eprintln!("[email] 未配置可用的 Resend 密钥，purpose={purpose} email={email} code={code}");
    }
    Ok(sent)
}

/// 校验验证码；失败已自增尝试次数，成功即消费。
pub(crate) async fn consume_code(
    st: &AppState,
    email: &str,
    purpose: &str,
    code: &str,
) -> Result<(), (StatusCode, Json<Value>)> {
    let code = code.trim();
    if code.len() != 6 || !code.chars().all(|c| c.is_ascii_digit()) {
        return Err(err(StatusCode::BAD_REQUEST, "验证码为 6 位数字"));
    }
    let now = lilyco_license::current_unix_secs() as i64;
    let row = st
        .db
        .email_latest_code(email, purpose, now)
        .await
        .map_err(|e| err(StatusCode::INTERNAL_SERVER_ERROR, e.to_string()))?
        .ok_or_else(|| err(StatusCode::BAD_REQUEST, "验证码不存在或已过期，请重新获取"))?;
    if row.attempts >= MAX_ATTEMPTS {
        return Err(err(
            StatusCode::TOO_MANY_REQUESTS,
            "验证码尝试次数过多，请重新获取",
        ));
    }
    if !code_matches(&st.license_secret, email, purpose, code, &row.code_hash) {
        let _ = st.db.email_bump_attempts(row.id).await;
        return Err(err(StatusCode::BAD_REQUEST, "验证码不正确"));
    }
    st.db
        .email_mark_consumed(row.id)
        .await
        .map_err(|e| err(StatusCode::INTERNAL_SERVER_ERROR, e.to_string()))?;
    Ok(())
}

