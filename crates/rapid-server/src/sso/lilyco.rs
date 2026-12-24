//! Native `lilyco-account` (`*.lilyco42.top`) shared-cookie & profile-sync driver.
//!
//! Supports two complementary verification paths matching `lilyco-account-serverless`:
//! 1. Zero-latency local HMAC-SHA256 verification of `ls2.*` stateless tokens
//!    with periodic `/api/v1/account/session` profile sync (gracefully degrading
//!    to the signed `ls2.*` identity if the upstream account API is transiently degraded).
//! 2. Short-TTL cached introspection of opaque D1 session tokens via
//!    `GET <account_origin>/api/v1/account/session` keyed by `sha256(token)`.
use std::{sync::Arc, time::Duration};

use axum::http::{HeaderMap, header};
use moka::sync::Cache;
use openidconnect::{ClientSecret, reqwest};
use serde::Deserialize;
use url::Url;

use super::{
    Identity, SetupError, endpoint, local,
    store::AccountStore,
    token::{now_unix, sha256_hex, verify_lilyco_ls2},
};

pub struct LilycoSettings {
    pub account_origin: String,
    pub origin: String,
    pub cookie_name: String,
    pub session_secret: Option<ClientSecret>,
    pub login_url: Option<String>,
    pub sync_ttl: Duration,
}

#[derive(Clone)]
struct CachedTokenIdentity {
    identity: Identity,
    issued_at: i64,
    synced_at: i64,
}

pub struct LilycoProvider {
    pub issuer: String,
    pub cookie_name: String,
    session_endpoint: Url,
    login_redirect: String,
    session_secret: Option<ClientSecret>,
    http: reqwest::Client,
    verified_cache: Cache<String, CachedTokenIdentity>,
    revoked_tokens: Cache<String, ()>,
    sync_ttl: Duration,
}

#[derive(Debug, Deserialize)]
struct AccountSessionResponse {
    ok: bool,
    #[serde(default)]
    id: Option<serde_json::Value>,
    #[serde(default)]
    user: Option<AccountSessionUser>,
}

#[derive(Debug, Deserialize)]
struct AccountSessionUser {
    id: serde_json::Value,
    #[serde(default)]
    username: Option<String>,
    #[serde(default)]
    email: Option<String>,
    #[serde(default)]
    name: Option<String>,
    #[serde(default)]
    picture: Option<String>,
    #[serde(default)]
    plan: Option<String>,
    #[serde(default)]
    expire_at: Option<i64>,
    #[serde(default)]
    roles: Vec<String>,
}

enum UpstreamResult {
    Authenticated(Box<Identity>),
    Unauthorized,
    Unavailable,
}

impl LilycoProvider {
    pub fn new(settings: LilycoSettings) -> Result<Self, SetupError> {
        let account = endpoint(&settings.account_origin, "RAPID_LILYCO_ACCOUNT_ORIGIN")?;
        let origin = endpoint(&settings.origin, "RAPID_PUBLIC_ORIGIN")?;
        if account.scheme() == "http" && !local(&origin) {
            return Err(SetupError::Config("RAPID_LILYCO_ACCOUNT_ORIGIN"));
        }
        if settings.cookie_name.trim().is_empty()
            || !settings
                .cookie_name
                .bytes()
                .all(|b| b.is_ascii_alphanumeric() || matches!(b, b'_' | b'-'))
        {
            return Err(SetupError::Config("RAPID_LILYCO_COOKIE_NAME"));
        }
        let issuer = account.origin().ascii_serialization();
        let session_endpoint = Url::parse(&format!("{issuer}/api/v1/account/session"))
            .map_err(|_| SetupError::Config("RAPID_LILYCO_ACCOUNT_ORIGIN"))?;
        let login_redirect = match settings.login_url {
            Some(url) => {
                let parsed = Url::parse(&url)
                    .ok()
                    .filter(|u| {
                        u.scheme() == "https"
                            || (u.scheme() == "http" && local(&origin) && local(u))
                    })
                    .ok_or(SetupError::Config("RAPID_LILYCO_LOGIN_URL"))?;
                parsed.to_string()
            }
            None => format!(
                "{issuer}/account/?next={}",
                urlencoding_origin(&origin.origin().ascii_serialization())
            ),
        };
        let http = reqwest::Client::builder()
            .https_only(account.scheme() == "https")
            .redirect(reqwest::redirect::Policy::none())
            .timeout(Duration::from_secs(4))
            .build()
            .map_err(|_| SetupError::Discovery)?;
        Ok(Self {
            issuer,
            cookie_name: settings.cookie_name,
            session_endpoint,
            login_redirect,
            session_secret: settings.session_secret,
            http,
            verified_cache: Cache::builder()
                .max_capacity(32_768)
                .time_to_live(settings.sync_ttl)
                .build(),
            revoked_tokens: Cache::builder()
                .max_capacity(32_768)
                .time_to_live(Duration::from_secs(24 * 3600))
                .build(),
            sync_ttl: settings.sync_ttl,
        })
    }

    pub fn login_url(&self) -> &str {
        &self.login_redirect
    }

    /// Extract all candidate tokens from Cookie (`lilyco_session`) and `Authorization: Bearer`.
    /// Scanning every matching cookie avoids legacy host-only cookies shadowing `.lilyco42.top`.
    pub fn extract_tokens(&self, headers: &HeaderMap) -> Vec<String> {
        let mut out = Vec::new();
        for value in headers.get_all(header::COOKIE) {
            let Ok(raw) = value.to_str() else { continue };
            for pair in raw.split(';') {
                let Some((name, val)) = pair.trim().split_once('=') else {
                    continue;
                };
                if name.trim() == self.cookie_name {
                    let token = val.trim();
                    if !token.is_empty() && !out.iter().any(|existing| existing == token) {
                        out.push(token.to_owned());
                    }
                }
            }
        }
        if let Some(auth) = headers
            .get(header::AUTHORIZATION)
            .and_then(|v| v.to_str().ok())
        {
            let trimmed = auth.trim();
            if let Some(bearer) = trimmed
                .strip_prefix("Bearer ")
                .or_else(|| trimmed.strip_prefix("bearer "))
            {
                let token = bearer.trim();
                if !token.is_empty() && !out.iter().any(|existing| existing == token) {
                    out.push(token.to_owned());
                }
            }
        }
        out
    }

    pub async fn authenticate(
        &self,
        headers: &HeaderMap,
        store: &Arc<dyn AccountStore>,
        force_refresh: bool,
    ) -> Option<(Identity, String)> {
        let tokens = self.extract_tokens(headers);
        let now = now_unix();
        for token in tokens {
            let digest = sha256_hex(token.as_bytes());
            if self.revoked_tokens.get(&digest).is_some() {
                continue;
            }
            if !force_refresh && let Some(cached) = self.verified_cache.get(&digest) {
                let revoked = store
                    .is_revoked(
                        &cached.identity.issuer,
                        &cached.identity.subject,
                        cached.issued_at,
                    )
                    .await
                    .unwrap_or(false);
                if revoked {
                    self.verified_cache.invalidate(&digest);
                    continue;
                }
                let mut identity = cached.identity;
                if let Ok(Some(projected)) = store.get(&identity.issuer, &identity.subject).await
                    && projected.synced_at >= cached.synced_at
                {
                    identity = projected.identity;
                }
                return Some((identity, digest));
            }

            if let Some(identity) = self
                .verify_candidate(&token, &digest, store, now, force_refresh)
                .await
            {
                return Some((identity, digest));
            }
        }
        None
    }

    async fn verify_candidate(
        &self,
        token: &str,
        digest: &str,
        store: &Arc<dyn AccountStore>,
        now: i64,
        force_refresh: bool,
    ) -> Option<Identity> {
        // Path 1: Fast local HMAC verification for stateless `ls2.*` tokens.
        if token.starts_with("ls2.")
            && let Some(ref secret) = self.session_secret
        {
            let verified = verify_lilyco_ls2(secret.secret(), token, &self.issuer, now)?;
            let revoked = store
                .is_revoked(
                    &verified.identity.issuer,
                    &verified.identity.subject,
                    verified.issued_at,
                )
                .await
                .unwrap_or(false);
            if revoked {
                return None;
            }
            let cached_projection = store
                .get(&verified.identity.issuer, &verified.identity.subject)
                .await
                .ok()
                .flatten();
            let stale = force_refresh
                || cached_projection.as_ref().is_none_or(|rec| {
                    now.saturating_sub(rec.synced_at)
                        >= i64::try_from(self.sync_ttl.as_secs()).unwrap_or(120)
                });
            let mut identity = match cached_projection {
                Some(ref rec) => verified.identity.merged_with(&rec.identity),
                None => verified.identity.clone(),
            };
            if stale {
                match self.introspect(token).await {
                    UpstreamResult::Authenticated(upstream) => {
                        if upstream.subject == identity.subject {
                            identity = identity.merged_with(&upstream);
                            identity.synced_at = Some(now);
                            let _ = store.upsert(&identity, now).await;
                        }
                    }
                    UpstreamResult::Unauthorized => {
                        self.verified_cache.invalidate(digest);
                        return None;
                    }
                    UpstreamResult::Unavailable => {
                        // Graceful degradation: trust the cryptographically verified `ls2.*`
                        // claims even if upstream D1 hits quota or times out.
                        if identity.synced_at.is_none() {
                            identity.synced_at = Some(now);
                        }
                        let _ = store.upsert(&identity, now).await;
                    }
                }
            }
            self.verified_cache.insert(
                digest.to_owned(),
                CachedTokenIdentity {
                    identity: identity.clone(),
                    issued_at: verified.issued_at,
                    synced_at: identity.synced_at.unwrap_or(now),
                },
            );
            return Some(identity);
        }

        // Path 2: Upstream introspection for opaque D1 tokens or when no local secret is shared.
        match self.introspect(token).await {
            UpstreamResult::Authenticated(boxed) => {
                let mut identity = *boxed;
                let floor = store
                    .revoked_before(&identity.issuer, &identity.subject)
                    .await
                    .unwrap_or(0);
                // Opaque session verified live against upstream: treat issuance as fresh
                // unless explicitly revoked later.
                let issued_at = now.max(floor.saturating_add(1));
                identity.synced_at = Some(now);
                let _ = store.upsert(&identity, now).await;
                self.verified_cache.insert(
                    digest.to_owned(),
                    CachedTokenIdentity {
                        identity: identity.clone(),
                        issued_at,
                        synced_at: now,
                    },
                );
                Some(identity)
            }
            UpstreamResult::Unauthorized | UpstreamResult::Unavailable => None,
        }
    }

    async fn introspect(&self, token: &str) -> UpstreamResult {
        let Ok(response) = self
            .http
            .get(self.session_endpoint.clone())
            .bearer_auth(token)
            .send()
            .await
        else {
            return UpstreamResult::Unavailable;
        };
        if matches!(response.status().as_u16(), 401 | 403) {
            return UpstreamResult::Unauthorized;
        }
        if !response.status().is_success() {
            return UpstreamResult::Unavailable;
        }
        let Ok(bytes) = response.bytes().await else {
            return UpstreamResult::Unavailable;
        };
        let Ok(parsed) = serde_json::from_slice::<AccountSessionResponse>(&bytes) else {
            return UpstreamResult::Unavailable;
        };
        if !parsed.ok {
            return UpstreamResult::Unauthorized;
        }
        let Some(user) = parsed.user else {
            return UpstreamResult::Unauthorized;
        };
        let subject =
            value_to_subject(&user.id).or_else(|| parsed.id.as_ref().and_then(value_to_subject));
        let Some(subject) = subject else {
            return UpstreamResult::Unavailable;
        };
        UpstreamResult::Authenticated(Box::new(Identity {
            issuer: self.issuer.clone(),
            subject,
            username: clean_opt(user.username.as_deref()),
            email: clean_opt(user.email.as_deref()),
            name: clean_opt(user.name.as_deref()),
            picture: clean_opt(user.picture.as_deref()),
            plan: clean_opt(user.plan.as_deref()),
            expire_at: user.expire_at,
            roles: user
                .roles
                .into_iter()
                .map(|r| r.trim().to_owned())
                .filter(|r| !r.is_empty())
                .collect(),
            synced_at: Some(now_unix()),
        }))
    }

    pub fn revoke_token_digest(&self, digest: &str) {
        self.verified_cache.invalidate(digest);
        self.revoked_tokens.insert(digest.to_owned(), ());
    }

    pub fn evict_subject(&self, issuer: &str, subject: &str) {
        let keys: Vec<String> = self
            .verified_cache
            .iter()
            .filter_map(|(key, value)| {
                (value.identity.issuer == issuer && value.identity.subject == subject)
                    .then(|| (*key).clone())
            })
            .collect();
        for key in keys {
            self.verified_cache.invalidate(&key);
        }
    }
}

fn value_to_subject(value: &serde_json::Value) -> Option<String> {
    match value {
        serde_json::Value::Number(num) => Some(num.to_string()),
        serde_json::Value::String(s) if !s.trim().is_empty() => Some(s.trim().to_owned()),
        _ => None,
    }
}

fn clean_opt(value: Option<&str>) -> Option<String> {
    value
        .map(str::trim)
        .filter(|value| !value.is_empty())
        .map(str::to_owned)
}

fn urlencoding_origin(origin: &str) -> String {
    let mut encoded = String::with_capacity(origin.len());
    for byte in origin.bytes() {
        if byte.is_ascii_alphanumeric() || matches!(byte, b'-' | b'_' | b'.' | b'~') {
            encoded.push(byte as char);
        } else {
            encoded.push('%');
            const HEX: &[u8; 16] = b"0123456789ABCDEF";
            encoded.push(HEX[(byte >> 4) as usize] as char);
            encoded.push(HEX[(byte & 0x0f) as usize] as char);
        }
    }
    encoded
}
