//! Constant-time HMAC tokens, stateless session envelopes (`rs1.*`),
//! Lilyco shared-cookie tokens (`ls2.*`), and webhook signature verification.
use std::time::{SystemTime, UNIX_EPOCH};

use base64::{Engine as _, engine::general_purpose::URL_SAFE_NO_PAD};
use hmac::{Hmac, Mac};
use serde::{Deserialize, Serialize, de::DeserializeOwned};
use sha2::{Digest, Sha256};
use subtle::ConstantTimeEq;

use super::Identity;

type HmacSha256 = Hmac<Sha256>;

/// Default Lilyco `ls2.*` token lifetime (30 days) used to estimate `iat` when
/// legacy `ls2.*` payloads omit an explicit `iat` field.
const LILYCO_DEFAULT_TTL_SECS: i64 = 2_592_000;

pub const SESSION_TOKEN_PREFIX: &str = "rs1";
pub const LILYCO_TOKEN_PREFIX: &str = "ls2";

pub fn now_unix() -> i64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map_or(0, |d| i64::try_from(d.as_secs()).unwrap_or(i64::MAX))
}

pub fn sha256_hex(input: &[u8]) -> String {
    let digest = Sha256::digest(input);
    encode_hex(&digest)
}

fn encode_hex(bytes: &[u8]) -> String {
    const HEX: &[u8; 16] = b"0123456789abcdef";
    let mut out = String::with_capacity(bytes.len() * 2);
    for &byte in bytes {
        out.push(HEX[(byte >> 4) as usize] as char);
        out.push(HEX[(byte & 0x0f) as usize] as char);
    }
    out
}

fn decode_hex_32(hex: &str) -> Option<[u8; 32]> {
    if hex.len() != 64 || !hex.is_ascii() {
        return None;
    }
    let bytes = hex.as_bytes();
    let mut out = [0u8; 32];
    for (idx, slot) in out.iter_mut().enumerate() {
        let hi = hex_nibble(bytes[idx * 2])?;
        let lo = hex_nibble(bytes[idx * 2 + 1])?;
        *slot = (hi << 4) | lo;
    }
    Some(out)
}

fn hex_nibble(byte: u8) -> Option<u8> {
    match byte {
        b'0'..=b'9' => Some(byte - b'0'),
        b'a'..=b'f' => Some(byte - b'a' + 10),
        b'A'..=b'F' => Some(byte - b'A' + 10),
        _ => None,
    }
}

pub fn hmac_sha256(secret: &str, message: &[u8]) -> [u8; 32] {
    let mut mac = HmacSha256::new_from_slice(secret.as_bytes()).expect("HMAC accepts any key size");
    mac.update(message);
    mac.finalize().into_bytes().into()
}

pub fn sign_stateless<T: Serialize>(
    secret: &str,
    prefix: &str,
    payload: &T,
) -> Result<String, serde_json::Error> {
    let body = URL_SAFE_NO_PAD.encode(serde_json::to_vec(payload)?);
    let signing_input = format!("{prefix}.{body}");
    let sig = URL_SAFE_NO_PAD.encode(hmac_sha256(secret, signing_input.as_bytes()));
    Ok(format!("{signing_input}.{sig}"))
}

pub fn verify_stateless<T: DeserializeOwned>(secret: &str, prefix: &str, token: &str) -> Option<T> {
    if secret.is_empty() {
        return None;
    }
    let mut parts = token.split('.');
    let head = parts.next()?;
    let body = parts.next()?;
    let sig = parts.next()?;
    if parts.next().is_some() || head != prefix || body.is_empty() || sig.is_empty() {
        return None;
    }
    let provided = URL_SAFE_NO_PAD.decode(sig).ok()?;
    let signing_input = format!("{head}.{body}");
    let expected = hmac_sha256(secret, signing_input.as_bytes());
    if !bool::from(expected.ct_eq(provided.as_slice())) {
        return None;
    }
    let raw = URL_SAFE_NO_PAD.decode(body).ok()?;
    serde_json::from_slice(&raw).ok()
}

pub fn sign_webhook_signature(secret: &str, body: &[u8]) -> String {
    format!("sha256={}", encode_hex(&hmac_sha256(secret, body)))
}

pub fn verify_webhook_signature(secret: &str, header_value: &str, body: &[u8]) -> bool {
    if secret.is_empty() {
        return false;
    }
    let Some(hex) = header_value.trim().strip_prefix("sha256=") else {
        return false;
    };
    let Some(provided) = decode_hex_32(hex) else {
        return false;
    };
    let expected = hmac_sha256(secret, body);
    bool::from(expected.ct_eq(&provided))
}

/// Multi-instance restart-safe signed session payload stored in `__Host-rapid-session` (`rs1.*`).
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct SessionEnvelope {
    pub identity: Identity,
    pub iat: i64,
    pub exp: i64,
}

impl SessionEnvelope {
    pub fn seal(&self, secret: &str) -> Result<String, serde_json::Error> {
        sign_stateless(secret, SESSION_TOKEN_PREFIX, self)
    }

    pub fn open(secret: &str, token: &str, now: i64) -> Option<Self> {
        let envelope: Self = verify_stateless(secret, SESSION_TOKEN_PREFIX, token)?;
        if envelope.exp < now {
            return None;
        }
        Some(envelope)
    }
}

/// Stateless Lilyco `ls2.*` token claims produced by `lilyco-account-serverless`.
#[derive(Clone, Debug, Deserialize)]
struct LilycoStatelessClaims {
    uid: serde_json::Value,
    #[serde(default)]
    u: String,
    #[serde(default)]
    e: String,
    #[serde(default)]
    exp: Option<i64>,
    #[serde(default)]
    iat: Option<i64>,
}

/// Verified Lilyco `ls2.*` identity and issuance metadata.
#[derive(Clone, Debug)]
pub struct VerifiedLilycoToken {
    pub identity: Identity,
    pub issued_at: i64,
    pub explicit_iat: bool,
}

pub fn verify_lilyco_ls2(
    secret: &str,
    token: &str,
    issuer: &str,
    now: i64,
) -> Option<VerifiedLilycoToken> {
    let claims: LilycoStatelessClaims = verify_stateless(secret, LILYCO_TOKEN_PREFIX, token)?;
    if claims.exp.is_some_and(|exp| exp < now) {
        return None;
    }
    let subject = match &claims.uid {
        serde_json::Value::Number(num) => num.to_string(),
        serde_json::Value::String(s) if !s.trim().is_empty() => s.trim().to_owned(),
        _ => return None,
    };
    let username = (!claims.u.trim().is_empty()).then(|| claims.u.trim().to_owned());
    let email = (!claims.e.trim().is_empty()).then(|| claims.e.trim().to_owned());
    let (issued_at, explicit_iat) = match claims.iat {
        Some(iat) => (iat, true),
        None => (
            claims
                .exp
                .map_or(0, |exp| exp.saturating_sub(LILYCO_DEFAULT_TTL_SECS)),
            false,
        ),
    };
    Some(VerifiedLilycoToken {
        identity: Identity {
            issuer: issuer.to_owned(),
            subject,
            username,
            email,
            name: None,
            picture: None,
            plan: None,
            expire_at: None,
            roles: Vec::new(),
            synced_at: None,
        },
        issued_at,
        explicit_iat,
    })
}
