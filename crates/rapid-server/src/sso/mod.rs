//! Single-sign-on and cross-app account synchronization for Rapid applications.
//!
//! Supports two authentication & synchronization modes:
//! - **OIDC** (`RAPID_SSO_MODE=oidc`, default): OpenID Connect Authorization Code + PKCE S256,
//!   ID token + UserInfo profile synchronization, optional restart-safe signed stateless sessions
//!   (`rs1.*`), and Back-Channel Logout 1.0 (`POST /auth/sso/backchannel-logout`).
//! - **Lilyco Account** (`RAPID_SSO_MODE=lilyco`): Native `*.lilyco42.top` shared-cookie
//!   (`lilyco_session` `ls2.*` + opaque token introspection) and `Authorization: Bearer` support
//!   with short-TTL profile caching and graceful fallback.
//!
//! Both modes maintain a local read-only account projection and revocation ledger
//! (`AccountStore`, backed by bounded memory or persistent SQLite) and accept HMAC-signed
//! instant push notifications at `POST /auth/sso/sync`.
pub mod lilyco;
pub mod oidc;
pub mod store;
pub mod token;

use std::{collections::BTreeSet, env, path::PathBuf, sync::Arc, time::Duration};

use axum::{
    Extension, Json, Router,
    body::Bytes,
    extract::{Form, Query, Request, State},
    http::{HeaderMap, HeaderValue, StatusCode, header},
    middleware::{self, Next},
    response::{IntoResponse, Redirect, Response},
    routing::{get, post},
};
use axum_extra::extract::cookie::{Cookie, CookieJar, SameSite};
use moka::sync::Cache;
pub use openidconnect::ClientSecret;
use openidconnect::CsrfToken;
use serde::{Deserialize, Serialize};
use url::Url;

use self::{
    lilyco::{LilycoProvider, LilycoSettings},
    oidc::{OidcProvider, OidcSettings, PendingFlow, RefreshOutcome},
    store::{AccountStore, MemoryAccountStore, SqliteAccountStore, StoreSyncError},
    token::{SessionEnvelope, now_unix, sha256_hex, verify_webhook_signature},
};

const DEFAULT_SESSION_TTL_SECS: u64 = 8 * 3600;
const MIN_SESSION_TTL_SECS: u64 = 60;
const MAX_SESSION_TTL_SECS: u64 = 30 * 24 * 3600;

const DEFAULT_SYNC_TTL_SECS: u64 = 120;
const MIN_SYNC_TTL_SECS: u64 = 5;
const MAX_SYNC_TTL_SECS: u64 = 3600;

const MIN_HMAC_SECRET_LEN: usize = 32;
const DEFAULT_LILYCO_ACCOUNT_ORIGIN: &str = "https://lilyco42.top";
const DEFAULT_LILYCO_COOKIE_NAME: &str = "lilyco_session";

#[derive(Debug, thiserror::Error)]
pub enum SetupError {
    #[error("missing or invalid {0}")]
    Config(&'static str),
    #[error("OIDC discovery failed (check issuer, HTTPS, metadata and JWKS)")]
    Discovery,
    #[error("account sync store setup failed: {0}")]
    Store(#[from] StoreSyncError),
}

/// Authorization policy applied after authentication succeeds.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum AccessPolicy {
    /// Explicit non-empty subject allowlist (strict default for OIDC internal tools).
    Allowlist(BTreeSet<String>),
    /// Allow any user verified by the configured issuer.
    Authenticated,
    /// Allow verified users who hold at least one of the listed roles.
    Roles(BTreeSet<String>),
}

impl AccessPolicy {
    pub fn allows(&self, identity: &Identity) -> bool {
        match self {
            Self::Allowlist(subjects) => subjects.contains(&identity.subject),
            Self::Authenticated => true,
            Self::Roles(required) => identity.roles.iter().any(|role| required.contains(role)),
        }
    }

    fn validate(&self) -> Result<(), SetupError> {
        match self {
            Self::Allowlist(subjects)
                if subjects.is_empty() || subjects.iter().any(|s| s.trim().is_empty()) =>
            {
                Err(SetupError::Config("RAPID_OIDC_SUBJECTS"))
            }
            Self::Roles(roles) if roles.is_empty() || roles.iter().any(|r| r.trim().is_empty()) => {
                Err(SetupError::Config("RAPID_AUTH_ROLES"))
            }
            _ => Ok(()),
        }
    }
}

/// Authentication & synchronization backend mode.
pub enum Mode {
    Oidc {
        issuer: String,
        client: (String, ClientSecret),
    },
    Lilyco {
        account_origin: String,
        cookie_name: String,
        session_secret: Option<ClientSecret>,
        login_url: Option<String>,
    },
}

/// Complete SSO & account-synchronization configuration.
/// Keep all secrets out of logs, repositories, and browser bundles.
pub struct Config {
    pub origin: String,
    pub mode: Mode,
    pub policy: AccessPolicy,
    pub session_secret: Option<ClientSecret>,
    pub session_ttl: Duration,
    pub sync_ttl: Duration,
    pub webhook_secret: Option<ClientSecret>,
    pub account_db: Option<PathBuf>,
}

impl Config {
    pub fn oidc(
        origin: impl Into<String>,
        issuer: impl Into<String>,
        client_id: impl Into<String>,
        client_secret: ClientSecret,
        policy: AccessPolicy,
    ) -> Self {
        Self {
            origin: origin.into(),
            mode: Mode::Oidc {
                issuer: issuer.into(),
                client: (client_id.into(), client_secret),
            },
            policy,
            session_secret: None,
            session_ttl: Duration::from_secs(DEFAULT_SESSION_TTL_SECS),
            sync_ttl: Duration::from_secs(DEFAULT_SYNC_TTL_SECS),
            webhook_secret: None,
            account_db: None,
        }
    }

    pub fn lilyco(
        origin: impl Into<String>,
        account_origin: impl Into<String>,
        policy: AccessPolicy,
    ) -> Self {
        Self {
            origin: origin.into(),
            mode: Mode::Lilyco {
                account_origin: account_origin.into(),
                cookie_name: DEFAULT_LILYCO_COOKIE_NAME.to_owned(),
                session_secret: None,
                login_url: None,
            },
            policy,
            session_secret: None,
            session_ttl: Duration::from_secs(DEFAULT_SESSION_TTL_SECS),
            sync_ttl: Duration::from_secs(DEFAULT_SYNC_TTL_SECS),
            webhook_secret: None,
            account_db: None,
        }
    }

    pub fn from_env() -> Result<Self, SetupError> {
        let origin = read_required("RAPID_PUBLIC_ORIGIN")?;
        let mode_raw = read_optional("RAPID_SSO_MODE")
            .unwrap_or_else(|| "oidc".to_owned())
            .to_ascii_lowercase();
        let (mode, default_policy) = match mode_raw.as_str() {
            "oidc" => (
                Mode::Oidc {
                    issuer: read_required("RAPID_OIDC_ISSUER")?,
                    client: (
                        read_required("RAPID_OIDC_CLIENT_ID")?,
                        ClientSecret::new(read_required("RAPID_OIDC_CLIENT_SECRET")?),
                    ),
                },
                "allowlist",
            ),
            "lilyco" => (
                Mode::Lilyco {
                    account_origin: read_optional("RAPID_LILYCO_ACCOUNT_ORIGIN")
                        .unwrap_or_else(|| DEFAULT_LILYCO_ACCOUNT_ORIGIN.to_owned()),
                    cookie_name: read_optional("RAPID_LILYCO_COOKIE_NAME")
                        .unwrap_or_else(|| DEFAULT_LILYCO_COOKIE_NAME.to_owned()),
                    session_secret: read_optional("RAPID_LILYCO_SESSION_SECRET")
                        .map(ClientSecret::new),
                    login_url: read_optional("RAPID_LILYCO_LOGIN_URL"),
                },
                "authenticated",
            ),
            _ => return Err(SetupError::Config("RAPID_SSO_MODE")),
        };

        let policy_raw = read_optional("RAPID_AUTH_POLICY")
            .unwrap_or_else(|| default_policy.to_owned())
            .to_ascii_lowercase();
        let policy = match policy_raw.as_str() {
            "allowlist" => {
                let subjects: BTreeSet<String> =
                    serde_json::from_str(&read_required("RAPID_OIDC_SUBJECTS")?)
                        .map_err(|_| SetupError::Config("RAPID_OIDC_SUBJECTS"))?;
                AccessPolicy::Allowlist(subjects)
            }
            "authenticated" => AccessPolicy::Authenticated,
            "roles" => {
                let roles: BTreeSet<String> =
                    serde_json::from_str(&read_required("RAPID_AUTH_ROLES")?)
                        .map_err(|_| SetupError::Config("RAPID_AUTH_ROLES"))?;
                AccessPolicy::Roles(roles)
            }
            _ => return Err(SetupError::Config("RAPID_AUTH_POLICY")),
        };

        let session_ttl = Duration::from_secs(read_u64_range(
            "RAPID_SESSION_TTL_SECS",
            DEFAULT_SESSION_TTL_SECS,
            MIN_SESSION_TTL_SECS,
            MAX_SESSION_TTL_SECS,
        )?);
        let sync_ttl = Duration::from_secs(read_u64_range(
            "RAPID_SYNC_TTL_SECS",
            DEFAULT_SYNC_TTL_SECS,
            MIN_SYNC_TTL_SECS,
            MAX_SYNC_TTL_SECS,
        )?);
        let session_secret = read_optional("RAPID_SESSION_SECRET").map(ClientSecret::new);
        let webhook_secret = read_optional("RAPID_SYNC_WEBHOOK_SECRET").map(ClientSecret::new);
        let account_db = read_optional("RAPID_ACCOUNT_SYNC_DB").map(PathBuf::from);

        Ok(Self {
            origin,
            mode,
            policy,
            session_secret,
            session_ttl,
            sync_ttl,
            webhook_secret,
            account_db,
        })
    }
}

fn read_required(key: &'static str) -> Result<String, SetupError> {
    read_optional(key).ok_or(SetupError::Config(key))
}

fn read_optional(key: &str) -> Option<String> {
    env::var(key)
        .ok()
        .map(|s| s.trim().to_owned())
        .filter(|s| !s.is_empty())
}

fn read_u64_range(key: &'static str, default: u64, min: u64, max: u64) -> Result<u64, SetupError> {
    let Some(raw) = read_optional(key) else {
        return Ok(default);
    };
    let parsed = raw.parse::<u64>().map_err(|_| SetupError::Config(key))?;
    if !(min..=max).contains(&parsed) {
        return Err(SetupError::Config(key));
    }
    Ok(parsed)
}

pub(crate) fn local(url: &Url) -> bool {
    matches!(url.host_str(), Some("127.0.0.1" | "[::1]" | "localhost"))
}

pub(crate) fn endpoint(value: &str, key: &'static str) -> Result<Url, SetupError> {
    Url::parse(value)
        .ok()
        .filter(|url| {
            (url.scheme() == "https" || (url.scheme() == "http" && local(url)))
                && url.username().is_empty()
                && url.password().is_none()
                && url.query().is_none()
                && url.fragment().is_none()
        })
        .ok_or(SetupError::Config(key))
}

/// Authenticated account identity attached to protected Axum handlers via `Extension<Identity>`.
///
/// Always key business records on `(identity.issuer, identity.subject)` (or `identity.account_key()`),
/// never on mutable fields such as `username` or `email`.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Identity {
    pub issuer: String,
    pub subject: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub username: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub email: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub name: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub picture: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub plan: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub expire_at: Option<i64>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub roles: Vec<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub synced_at: Option<i64>,
}

impl Identity {
    pub fn minimal(issuer: impl Into<String>, subject: impl Into<String>) -> Self {
        Self {
            issuer: issuer.into(),
            subject: subject.into(),
            username: None,
            email: None,
            name: None,
            picture: None,
            plan: None,
            expire_at: None,
            roles: Vec::new(),
            synced_at: None,
        }
    }

    /// Immutable composite key `(issuer, subject)` for foreign keys in business tables.
    pub fn key(&self) -> (&str, &str) {
        (&self.issuer, &self.subject)
    }

    /// Canonical single-column immutable key combining `issuer` and `subject`.
    pub fn account_key(&self) -> String {
        format!("{}|{}", self.issuer, self.subject)
    }

    pub fn has_role(&self, role: &str) -> bool {
        self.roles.iter().any(|existing| existing == role)
    }

    pub fn display_name(&self) -> &str {
        self.name
            .as_deref()
            .or(self.username.as_deref())
            .or(self.email.as_deref())
            .unwrap_or(&self.subject)
    }

    pub fn has_profile(&self) -> bool {
        self.username.is_some()
            || self.email.is_some()
            || self.name.is_some()
            || self.picture.is_some()
            || self.plan.is_some()
            || self.expire_at.is_some()
            || !self.roles.is_empty()
    }

    pub fn merged_with(&self, newer: &Self) -> Self {
        Self {
            issuer: self.issuer.clone(),
            subject: self.subject.clone(),
            username: newer.username.clone().or_else(|| self.username.clone()),
            email: newer.email.clone().or_else(|| self.email.clone()),
            name: newer.name.clone().or_else(|| self.name.clone()),
            picture: newer.picture.clone().or_else(|| self.picture.clone()),
            plan: newer.plan.clone().or_else(|| self.plan.clone()),
            expire_at: newer.expire_at.or(self.expire_at),
            roles: if newer.roles.is_empty() {
                self.roles.clone()
            } else {
                newer.roles.clone()
            },
            synced_at: newer.synced_at.or(self.synced_at),
        }
    }
}

#[derive(Clone)]
struct StoredSession {
    identity: Identity,
    issued_at: i64,
    last_synced_at: i64,
    access_token: Option<String>,
}

enum Backend {
    Oidc(Box<OidcProvider>),
    Lilyco(Box<LilycoProvider>),
}

struct Service {
    backend: Backend,
    origin: String,
    policy: AccessPolicy,
    store: Arc<dyn AccountStore>,
    session_secret: Option<ClientSecret>,
    session_ttl: Duration,
    sync_ttl: Duration,
    webhook_secret: Option<ClientSecret>,
    pending: Cache<String, Arc<PendingFlow>>,
    sessions: Cache<String, StoredSession>,
    revoked_sessions: Cache<String, ()>,
}

impl Service {
    fn cookie(&self, kind: &str, value: String) -> Cookie<'static> {
        let secure = self.origin.starts_with("https://");
        let prefix = if secure { "__Host-" } else { "" };
        Cookie::build((format!("{prefix}rapid-{kind}"), value))
            .secure(secure)
            .http_only(true)
            .same_site(SameSite::Lax)
            .path("/")
            .build()
    }

    fn issuer(&self) -> &str {
        match &self.backend {
            Backend::Oidc(provider) => &provider.issuer,
            Backend::Lilyco(provider) => &provider.issuer,
        }
    }

    fn invalidate_session_cookie(&self, jar: &CookieJar) {
        if let Some(cookie) = jar.get(self.cookie("session", String::new()).name()) {
            let value = cookie.value();
            self.sessions.invalidate(value);
            self.revoked_sessions
                .insert(sha256_hex(value.as_bytes()), ());
        }
    }

    fn evict_subject_sessions(&self, issuer: &str, subject: &str) {
        let keys: Vec<String> = self
            .sessions
            .iter()
            .filter_map(|(key, value)| {
                (value.identity.issuer == issuer && value.identity.subject == subject)
                    .then(|| (*key).clone())
            })
            .collect();
        for key in keys {
            self.sessions.invalidate(&key);
        }
        if let Backend::Lilyco(provider) = &self.backend {
            provider.evict_subject(issuer, subject);
        }
    }

    fn refresh_subject_sessions(&self, identity: &Identity, synced_at: i64) {
        let updates: Vec<(String, StoredSession)> = self
            .sessions
            .iter()
            .filter_map(|(key, value)| {
                if value.identity.issuer == identity.issuer
                    && value.identity.subject == identity.subject
                {
                    let mut updated = value.clone();
                    updated.identity = identity.clone();
                    updated.last_synced_at = synced_at;
                    Some(((*key).clone(), updated))
                } else {
                    None
                }
            })
            .collect();
        for (key, session) in updates {
            self.sessions.insert(key, session);
        }
        if let Backend::Lilyco(provider) = &self.backend {
            // Evict cached Lilyco token projections so the next request overlays the updated store row.
            provider.evict_subject(&identity.issuer, &identity.subject);
        }
    }

    async fn resolve_oidc_session(
        &self,
        jar: &CookieJar,
        force_refresh: bool,
    ) -> Option<(Identity, Option<String>)> {
        let cookie_name = self.cookie("session", String::new());
        let raw_cookie = jar.get(cookie_name.name())?.value().to_owned();
        let digest = sha256_hex(raw_cookie.as_bytes());
        if self.revoked_sessions.get(&digest).is_some() {
            return None;
        }
        let now = now_unix();

        // Load from in-memory cache first; fall back to stateless signed `rs1.*` envelope.
        let mut session = if let Some(found) = self.sessions.get(&raw_cookie) {
            found
        } else {
            let secret = self.session_secret.as_ref()?;
            let envelope = SessionEnvelope::open(secret.secret(), &raw_cookie, now)?;
            StoredSession {
                last_synced_at: envelope.identity.synced_at.unwrap_or(envelope.iat),
                identity: envelope.identity,
                issued_at: envelope.iat,
                access_token: None,
            }
        };

        if self
            .store
            .is_revoked(
                &session.identity.issuer,
                &session.identity.subject,
                session.issued_at,
            )
            .await
            .unwrap_or(false)
        {
            self.sessions.invalidate(&raw_cookie);
            return None;
        }

        // Overlay any fresher (or same-second) account projection pushed via webhook or another worker.
        if let Ok(Some(projected)) = self
            .store
            .get(&session.identity.issuer, &session.identity.subject)
            .await
            && projected.synced_at >= session.last_synced_at
        {
            session.identity = projected.identity;
            session.last_synced_at = projected.synced_at;
            self.sessions.insert(raw_cookie.clone(), session.clone());
        }

        // Stale-while-revalidate against OIDC UserInfo when access token is held.
        let sync_ttl = i64::try_from(self.sync_ttl.as_secs()).unwrap_or(120);
        if let Backend::Oidc(provider) = &self.backend
            && provider.has_userinfo()
            && let Some(ref access_token) = session.access_token
            && (force_refresh || now.saturating_sub(session.last_synced_at) >= sync_ttl)
        {
            match provider
                .fetch_userinfo(access_token, &session.identity.subject)
                .await
            {
                RefreshOutcome::Updated(fresh) => {
                    session.identity = session.identity.merged_with(&fresh);
                    session.last_synced_at = now;
                    let _ = self.store.upsert(&session.identity, now).await;
                    self.sessions.insert(raw_cookie.clone(), session.clone());
                }
                RefreshOutcome::Revoked => {
                    self.sessions.invalidate(&raw_cookie);
                    self.revoked_sessions.insert(digest, ());
                    return None;
                }
                RefreshOutcome::Unavailable => {}
            }
        }

        let refreshed_cookie = if force_refresh && let Some(ref secret) = self.session_secret {
            let envelope = SessionEnvelope {
                identity: session.identity.clone(),
                iat: session.issued_at,
                exp: now.saturating_add(i64::try_from(self.session_ttl.as_secs()).unwrap_or(28800)),
            };
            envelope.seal(secret.secret()).ok()
        } else {
            None
        };

        Some((session.identity, refreshed_cookie))
    }
}

/// Protect all routes except health probes, robots.txt, and SSO/sync endpoints.
/// Mount only once, at the root.
pub async fn protect(app: Router, config: Config) -> Result<Router, SetupError> {
    let store: Arc<dyn AccountStore> = match &config.account_db {
        Some(path) => Arc::new(SqliteAccountStore::open(path)?),
        None => Arc::new(MemoryAccountStore::default()),
    };
    protect_with_store(app, config, store).await
}

/// Same as [`protect`], allowing callers to supply a shared or custom [`AccountStore`].
pub async fn protect_with_store(
    app: Router,
    config: Config,
    store: Arc<dyn AccountStore>,
) -> Result<Router, SetupError> {
    let origin_url = endpoint(&config.origin, "RAPID_PUBLIC_ORIGIN")?;
    if origin_url.path() != "/" {
        return Err(SetupError::Config("RAPID_PUBLIC_ORIGIN"));
    }
    let origin = origin_url.origin().ascii_serialization();
    config.policy.validate()?;

    if let Some(ref secret) = config.session_secret
        && secret.secret().len() < MIN_HMAC_SECRET_LEN
    {
        return Err(SetupError::Config("RAPID_SESSION_SECRET"));
    }
    if let Some(ref secret) = config.webhook_secret
        && secret.secret().len() < MIN_HMAC_SECRET_LEN
    {
        return Err(SetupError::Config("RAPID_SYNC_WEBHOOK_SECRET"));
    }

    let backend = match config.mode {
        Mode::Oidc { issuer, client } => {
            if client.0.trim().is_empty() {
                return Err(SetupError::Config("RAPID_OIDC_CLIENT_ID"));
            }
            if client.1.secret().trim().is_empty() {
                return Err(SetupError::Config("RAPID_OIDC_CLIENT_SECRET"));
            }
            Backend::Oidc(Box::new(
                OidcProvider::discover(OidcSettings {
                    issuer,
                    origin: origin.clone(),
                    client_id: client.0,
                    client_secret: client.1,
                })
                .await?,
            ))
        }
        Mode::Lilyco {
            account_origin,
            cookie_name,
            session_secret,
            login_url,
        } => Backend::Lilyco(Box::new(LilycoProvider::new(LilycoSettings {
            account_origin,
            origin: origin.clone(),
            cookie_name,
            session_secret,
            login_url,
            sync_ttl: config.sync_ttl,
        })?)),
    };

    let service = Arc::new(Service {
        backend,
        origin,
        policy: config.policy,
        store,
        session_secret: config.session_secret,
        session_ttl: config.session_ttl,
        sync_ttl: config.sync_ttl,
        webhook_secret: config.webhook_secret,
        pending: Cache::builder()
            .max_capacity(4096)
            .time_to_live(Duration::from_secs(300))
            .build(),
        sessions: Cache::builder()
            .max_capacity(16_384)
            .time_to_live(config.session_ttl)
            .build(),
        revoked_sessions: Cache::builder()
            .max_capacity(32_768)
            .time_to_live(config.session_ttl)
            .build(),
    });

    let public = Router::new()
        .route("/auth/sso/login", get(login))
        .route("/auth/sso/callback", get(callback))
        .route("/auth/sso/sync", post(sync_webhook))
        .route("/auth/sso/backchannel-logout", post(backchannel_logout))
        .with_state(service.clone());

    Ok(app
        .route(
            "/auth/me",
            get(|Extension(user): Extension<Identity>| async { Json(user) }),
        )
        .route("/auth/sync", post(sync_self).with_state(service.clone()))
        .route("/auth/logout", post(logout).with_state(service.clone()))
        .layer(middleware::from_fn_with_state(service, authorize))
        .merge(public)
        .layer(middleware::map_response(private_response)))
}

async fn private_response(mut res: Response) -> Response {
    let headers = res.headers_mut();
    headers.insert(header::CACHE_CONTROL, HeaderValue::from_static("no-store"));
    headers.insert(
        header::REFERRER_POLICY,
        HeaderValue::from_static("no-referrer"),
    );
    headers.insert(
        "x-robots-tag",
        HeaderValue::from_static("noindex, nofollow"),
    );
    res
}

async fn authorize(
    State(service): State<Arc<Service>>,
    jar: CookieJar,
    mut req: Request,
    next: Next,
) -> Response {
    if req.method().is_safe() && matches!(req.uri().path(), "/healthz" | "/readyz" | "/robots.txt")
    {
        return next.run(req).await;
    }

    let (identity, used_cookie) = match &service.backend {
        Backend::Oidc(_) => {
            let Some((identity, _)) = service.resolve_oidc_session(&jar, false).await else {
                return StatusCode::UNAUTHORIZED.into_response();
            };
            (identity, true)
        }
        Backend::Lilyco(provider) => {
            let has_cookie = req
                .headers()
                .get_all(header::COOKIE)
                .iter()
                .filter_map(|v| v.to_str().ok())
                .any(|raw| {
                    raw.split(';')
                        .filter_map(|pair| pair.trim().split_once('='))
                        .any(|(name, val)| {
                            name.trim() == provider.cookie_name && !val.trim().is_empty()
                        })
                });
            let Some((identity, _)) = provider
                .authenticate(req.headers(), &service.store, false)
                .await
            else {
                return StatusCode::UNAUTHORIZED.into_response();
            };
            (identity, has_cookie)
        }
    };

    if !service.policy.allows(&identity) {
        return StatusCode::FORBIDDEN.into_response();
    }
    if !req.method().is_safe() && used_cookie && !same_origin(req.headers(), &service.origin) {
        return StatusCode::FORBIDDEN.into_response();
    }

    req.extensions_mut().insert(identity);
    req.extensions_mut().insert(service.store.clone());
    next.run(req).await
}

fn same_origin(headers: &HeaderMap, origin: &str) -> bool {
    headers
        .get(header::ORIGIN)
        .is_some_and(|value| value == origin)
}

async fn login(State(service): State<Arc<Service>>, jar: CookieJar) -> Response {
    match &service.backend {
        Backend::Oidc(provider) => {
            let (url, pending) = provider.start_login();
            // The browser binding never travels to the identity provider.
            let binding = CsrfToken::new_random().secret().clone();
            service.pending.insert(binding.clone(), Arc::new(pending));
            (
                jar.add(service.cookie("flow", binding)),
                Redirect::to(url.as_str()),
            )
                .into_response()
        }
        Backend::Lilyco(provider) => Redirect::to(provider.login_url()).into_response(),
    }
}

#[derive(Deserialize)]
struct Callback {
    code: String,
    state: String,
    iss: Option<String>,
}

async fn callback(
    State(service): State<Arc<Service>>,
    jar: CookieJar,
    Query(query): Query<Callback>,
) -> Result<impl IntoResponse, StatusCode> {
    let Backend::Oidc(provider) = &service.backend else {
        return Err(StatusCode::NOT_FOUND);
    };
    let flow = service.cookie("flow", String::new());
    let binding = jar.get(flow.name()).ok_or(StatusCode::BAD_REQUEST)?;
    let pending = service
        .pending
        .remove(binding.value())
        .ok_or(StatusCode::BAD_REQUEST)?;
    if pending.state != CsrfToken::new(query.state)
        || query.code.is_empty()
        || query.iss.is_some_and(|iss| iss != provider.issuer)
    {
        return Err(StatusCode::BAD_REQUEST);
    }
    let outcome = provider.exchange(&pending, query.code).await?;
    if !service.policy.allows(&outcome.identity) {
        return Err(StatusCode::FORBIDDEN);
    }

    let now = now_unix();
    let prev_floor = service
        .store
        .revoked_before(&outcome.identity.issuer, &outcome.identity.subject)
        .await
        .unwrap_or(0);
    // Ensure a brand-new interactive login succeeds even if it occurs in the
    // exact same second as a prior revocation.
    let issued_at = now.max(prev_floor.saturating_add(1));

    let _ = service.store.upsert(&outcome.identity, now).await;
    service.invalidate_session_cookie(&jar);

    let session_value = if let Some(ref secret) = service.session_secret {
        let envelope = SessionEnvelope {
            identity: outcome.identity.clone(),
            iat: issued_at,
            exp: now.saturating_add(i64::try_from(service.session_ttl.as_secs()).unwrap_or(28800)),
        };
        envelope
            .seal(secret.secret())
            .map_err(|_| StatusCode::INTERNAL_SERVER_ERROR)?
    } else {
        CsrfToken::new_random().secret().clone()
    };

    service.sessions.insert(
        session_value.clone(),
        StoredSession {
            identity: outcome.identity,
            issued_at,
            last_synced_at: now,
            access_token: outcome.access_token,
        },
    );

    Ok((
        jar.remove(flow)
            .add(service.cookie("session", session_value)),
        Redirect::to("/"),
    ))
}

async fn sync_self(
    State(service): State<Arc<Service>>,
    jar: CookieJar,
    headers: HeaderMap,
) -> Response {
    match &service.backend {
        Backend::Oidc(_) => {
            let Some((identity, refreshed_cookie)) = service.resolve_oidc_session(&jar, true).await
            else {
                return StatusCode::UNAUTHORIZED.into_response();
            };
            if !service.policy.allows(&identity) {
                return StatusCode::FORBIDDEN.into_response();
            }
            if let Some(token) = refreshed_cookie {
                (jar.add(service.cookie("session", token)), Json(identity)).into_response()
            } else {
                Json(identity).into_response()
            }
        }
        Backend::Lilyco(provider) => {
            let Some((identity, _)) = provider.authenticate(&headers, &service.store, true).await
            else {
                return StatusCode::UNAUTHORIZED.into_response();
            };
            if !service.policy.allows(&identity) {
                return StatusCode::FORBIDDEN.into_response();
            }
            Json(identity).into_response()
        }
    }
}

#[derive(Deserialize, Default)]
struct LogoutQuery {
    #[serde(default)]
    all: Option<String>,
}

async fn logout(
    State(service): State<Arc<Service>>,
    jar: CookieJar,
    headers: HeaderMap,
    Query(query): Query<LogoutQuery>,
    Extension(user): Extension<Identity>,
) -> impl IntoResponse {
    let global = matches!(query.all.as_deref(), Some("1" | "true" | "yes"));
    if global {
        let now = now_unix();
        let _ = service.store.revoke(&user.issuer, &user.subject, now).await;
        service.evict_subject_sessions(&user.issuer, &user.subject);
    }
    match &service.backend {
        Backend::Oidc(_) => {
            service.invalidate_session_cookie(&jar);
        }
        Backend::Lilyco(provider) => {
            for token in provider.extract_tokens(&headers) {
                provider.revoke_token_digest(&sha256_hex(token.as_bytes()));
            }
        }
    }
    (
        jar.remove(service.cookie("session", String::new())),
        StatusCode::NO_CONTENT,
    )
}

/// Signed account synchronization webhook payload pushed from the identity provider.
#[derive(Debug, Deserialize)]
#[serde(tag = "event", rename_all = "snake_case")]
pub enum SyncEvent {
    #[serde(rename = "account.updated")]
    AccountUpdated {
        #[serde(default)]
        issuer: Option<String>,
        subject: String,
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
        roles: Option<Vec<String>>,
    },
    #[serde(rename = "account.revoked", alias = "session.logout")]
    AccountRevoked {
        #[serde(default)]
        issuer: Option<String>,
        subject: String,
        #[serde(default)]
        revoked_before: Option<i64>,
    },
    #[serde(rename = "account.deleted")]
    AccountDeleted {
        #[serde(default)]
        issuer: Option<String>,
        subject: String,
        #[serde(default)]
        revoked_before: Option<i64>,
    },
}

async fn sync_webhook(
    State(service): State<Arc<Service>>,
    headers: HeaderMap,
    body: Bytes,
) -> StatusCode {
    let Some(ref secret) = service.webhook_secret else {
        return StatusCode::NOT_FOUND;
    };
    let Some(signature) = headers
        .get("x-rapid-signature")
        .and_then(|value| value.to_str().ok())
    else {
        return StatusCode::UNAUTHORIZED;
    };
    if !verify_webhook_signature(secret.secret(), signature, &body) {
        return StatusCode::UNAUTHORIZED;
    }
    let Ok(event) = serde_json::from_slice::<SyncEvent>(&body) else {
        return StatusCode::BAD_REQUEST;
    };
    let now = now_unix();
    let default_issuer = service.issuer().to_owned();
    match event {
        SyncEvent::AccountUpdated {
            issuer,
            subject,
            username,
            email,
            name,
            picture,
            plan,
            expire_at,
            roles,
        } => {
            if subject.trim().is_empty() {
                return StatusCode::BAD_REQUEST;
            }
            let issuer = issuer.unwrap_or(default_issuer);
            if issuer != service.issuer() {
                return StatusCode::BAD_REQUEST;
            }
            let existing = service
                .store
                .get(&issuer, &subject)
                .await
                .ok()
                .flatten()
                .map(|rec| rec.identity);
            let incoming = Identity {
                issuer: issuer.clone(),
                subject: subject.clone(),
                username,
                email,
                name,
                picture,
                plan,
                expire_at,
                roles: roles.clone().unwrap_or_default(),
                synced_at: Some(now),
            };
            let mut merged = match existing {
                Some(prev) => prev.merged_with(&incoming),
                None => incoming,
            };
            if let Some(explicit_roles) = roles {
                merged.roles = explicit_roles;
            }
            if service.store.upsert(&merged, now).await.is_err() {
                return StatusCode::INTERNAL_SERVER_ERROR;
            }
            service.refresh_subject_sessions(&merged, now);
            StatusCode::NO_CONTENT
        }
        SyncEvent::AccountRevoked {
            issuer,
            subject,
            revoked_before,
        } => {
            if subject.trim().is_empty() {
                return StatusCode::BAD_REQUEST;
            }
            let issuer = issuer.unwrap_or(default_issuer);
            if issuer != service.issuer() {
                return StatusCode::BAD_REQUEST;
            }
            let floor = revoked_before.unwrap_or(now);
            if service
                .store
                .revoke(&issuer, &subject, floor)
                .await
                .is_err()
            {
                return StatusCode::INTERNAL_SERVER_ERROR;
            }
            service.evict_subject_sessions(&issuer, &subject);
            StatusCode::NO_CONTENT
        }
        SyncEvent::AccountDeleted {
            issuer,
            subject,
            revoked_before,
        } => {
            if subject.trim().is_empty() {
                return StatusCode::BAD_REQUEST;
            }
            let issuer = issuer.unwrap_or(default_issuer);
            if issuer != service.issuer() {
                return StatusCode::BAD_REQUEST;
            }
            let floor = revoked_before.unwrap_or(now);
            if service
                .store
                .delete(&issuer, &subject, floor)
                .await
                .is_err()
            {
                return StatusCode::INTERNAL_SERVER_ERROR;
            }
            service.evict_subject_sessions(&issuer, &subject);
            StatusCode::NO_CONTENT
        }
    }
}

#[derive(Deserialize)]
struct BackchannelLogoutForm {
    logout_token: String,
}

async fn backchannel_logout(
    State(service): State<Arc<Service>>,
    Form(form): Form<BackchannelLogoutForm>,
) -> StatusCode {
    let Backend::Oidc(provider) = &service.backend else {
        return StatusCode::NOT_FOUND;
    };
    let Ok(subject) = provider.verify_backchannel_logout(&form.logout_token) else {
        return StatusCode::BAD_REQUEST;
    };
    let now = now_unix();
    if service
        .store
        .revoke(&provider.issuer, &subject, now)
        .await
        .is_err()
    {
        return StatusCode::INTERNAL_SERVER_ERROR;
    }
    service.evict_subject_sessions(&provider.issuer, &subject);
    StatusCode::OK
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn plaintext_only_on_loopback_and_no_embedded_credentials_or_fragments() {
        for url in [
            "https://sso.example.org/tenant",
            "http://127.0.0.1:4000",
            "http://[::1]:4000",
        ] {
            assert!(endpoint(url, "issuer").is_ok(), "{url}");
        }
        for url in [
            "http://sso.example.org",
            "http://localhost.example.org",
            "https://user:pass@sso.example.org",
            "https://sso.example.org?a=1",
            "https://sso.example.org#frag",
        ] {
            assert!(endpoint(url, "issuer").is_err(), "{url}");
        }
    }

    #[tokio::test]
    async fn reject_empty_allowlist_and_bad_origins_before_discovery() {
        for origin in ["https://app.example.org/path", "http://localhost:5000"] {
            let config = Config::oidc(
                origin,
                "https://sso.example.org",
                "project",
                ClientSecret::new(CsrfToken::new_random().secret().clone()),
                AccessPolicy::Allowlist(BTreeSet::new()),
            );
            assert!(protect(Router::new(), config).await.is_err());
        }
    }

    #[tokio::test]
    async fn reject_short_hmac_secrets() {
        let mut config = Config::lilyco(
            "http://127.0.0.1:4000",
            "http://127.0.0.1:4001",
            AccessPolicy::Authenticated,
        );
        config.session_secret = Some(ClientSecret::new("too-short".into()));
        assert!(matches!(
            protect(Router::new(), config).await,
            Err(SetupError::Config("RAPID_SESSION_SECRET"))
        ));

        let mut config = Config::lilyco(
            "http://127.0.0.1:4000",
            "http://127.0.0.1:4001",
            AccessPolicy::Authenticated,
        );
        config.webhook_secret = Some(ClientSecret::new("too-short".into()));
        assert!(matches!(
            protect(Router::new(), config).await,
            Err(SetupError::Config("RAPID_SYNC_WEBHOOK_SECRET"))
        ));
    }

    #[test]
    fn minimal_identity_serializes_backwards_compatibly() {
        let id = Identity::minimal("https://sso.example.org", "member");
        let value = serde_json::to_value(&id).expect("serialize");
        assert_eq!(
            value,
            serde_json::json!({
                "issuer": "https://sso.example.org",
                "subject": "member"
            })
        );
    }

    #[test]
    fn access_policy_evaluates_allowlist_authenticated_and_roles() {
        let mut id = Identity::minimal("https://lilyco42.top", "42");
        id.roles = vec!["pro".into()];
        assert!(AccessPolicy::Authenticated.allows(&id));
        assert!(AccessPolicy::Allowlist(BTreeSet::from(["42".into()])).allows(&id));
        assert!(!AccessPolicy::Allowlist(BTreeSet::from(["99".into()])).allows(&id));
        assert!(AccessPolicy::Roles(BTreeSet::from(["pro".into()])).allows(&id));
        assert!(!AccessPolicy::Roles(BTreeSet::from(["admin".into()])).allows(&id));
    }
}
