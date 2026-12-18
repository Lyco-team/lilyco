//! Single-provider OpenID Connect for same-origin Rapid applications.
//! Bounded state is process-local. Use one instance or sticky routing.
use std::{collections::BTreeSet, env, sync::Arc, time::Duration};

use axum::{
    Extension, Json, Router,
    extract::{Query, Request, State},
    http::{HeaderMap, HeaderValue, StatusCode, header},
    middleware::{self, Next},
    response::{IntoResponse, Redirect, Response},
    routing::{get, post},
};
use axum_extra::extract::cookie::{Cookie, CookieJar, SameSite};
use moka::sync::Cache;
pub use openidconnect::ClientSecret;
use openidconnect::{
    AuthorizationCode, ClientId, CsrfToken, EndpointMaybeSet, EndpointNotSet, EndpointSet,
    IssuerUrl, Nonce, PkceCodeChallenge, PkceCodeVerifier, RedirectUrl, TokenResponse,
    core::{CoreAuthenticationFlow, CoreClient, CoreJwsSigningAlgorithm, CoreProviderMetadata},
    reqwest,
};
use serde::{Deserialize, Serialize};
use url::Url;

type Client = CoreClient<
    EndpointSet,
    EndpointNotSet,
    EndpointNotSet,
    EndpointNotSet,
    EndpointMaybeSet,
    EndpointMaybeSet,
>;

#[derive(Debug, thiserror::Error)]
pub enum SetupError {
    #[error("missing or invalid {0}")]
    Config(&'static str),
    #[error("OIDC discovery failed (check issuer, HTTPS, metadata and JWKS)")]
    Discovery,
}

/// One issuer, one application origin and an explicit subject allowlist.
/// Keep the client secret out of logs and browser configuration.
pub struct Config {
    pub issuer: String,
    pub origin: String,
    pub client: (String, ClientSecret),
    pub subjects: BTreeSet<String>,
}

impl Config {
    pub fn from_env() -> Result<Self, SetupError> {
        let read = |key| {
            env::var(key)
                .ok()
                .filter(|s| !s.trim().is_empty())
                .ok_or(SetupError::Config(key))
        };
        Ok(Self {
            issuer: read("RAPID_OIDC_ISSUER")?,
            origin: read("RAPID_PUBLIC_ORIGIN")?,
            client: (
                read("RAPID_OIDC_CLIENT_ID")?,
                ClientSecret::new(read("RAPID_OIDC_CLIENT_SECRET")?),
            ),
            subjects: serde_json::from_str(&read("RAPID_OIDC_SUBJECTS")?)
                .map_err(|_| SetupError::Config("RAPID_OIDC_SUBJECTS"))?,
        })
    }
}

fn local(url: &Url) -> bool {
    matches!(url.host_str(), Some("127.0.0.1" | "[::1]" | "localhost"))
}

fn endpoint(value: &str, key: &'static str) -> Result<Url, SetupError> {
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

struct Pending {
    state: CsrfToken,
    nonce: Nonce,
    verifier: PkceCodeVerifier,
}

/// Available to protected Axum handlers via Extension<Identity>.
#[derive(Clone, Serialize)]
pub struct Identity {
    pub issuer: String,
    pub subject: String,
}

struct Provider {
    issuer: String,
    client: Client,
    http: reqwest::Client,
    subjects: BTreeSet<String>,
}

struct Service {
    provider: Provider,
    origin: String,
    pending: Cache<String, Arc<Pending>>,
    sessions: Cache<String, Identity>,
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

    fn invalidate(&self, jar: &CookieJar) {
        if let Some(id) = jar.get(self.cookie("session", String::new()).name()) {
            self.sessions.invalidate(id.value());
        }
    }
}

impl Provider {
    async fn discover(config: Config) -> Result<Self, SetupError> {
        let issuer = endpoint(&config.issuer, "RAPID_OIDC_ISSUER")?;
        if issuer.scheme() == "http" && !local(&endpoint(&config.origin, "RAPID_PUBLIC_ORIGIN")?) {
            return Err(SetupError::Config("RAPID_OIDC_ISSUER"));
        }
        if config.subjects.is_empty() || config.subjects.iter().any(|s| s.trim().is_empty()) {
            return Err(SetupError::Config("RAPID_OIDC_SUBJECTS"));
        }
        let http = reqwest::Client::builder()
            .https_only(issuer.scheme() == "https")
            .redirect(reqwest::redirect::Policy::none())
            .timeout(Duration::from_secs(10))
            .build()
            .map_err(|_| SetupError::Discovery)?;
        let metadata = CoreProviderMetadata::discover_async(
            IssuerUrl::new(config.issuer.clone()).map_err(|_| SetupError::Discovery)?,
            &http,
        )
        .await
        .map_err(|_| SetupError::Discovery)?;
        let token = metadata.token_endpoint().ok_or(SetupError::Discovery)?;
        for url in [
            metadata.authorization_endpoint().url(),
            token.url(),
            metadata.jwks_uri().url(),
        ] {
            if url.scheme() != "https"
                && !(issuer.scheme() == "http" && url.scheme() == "http" && local(url))
            {
                return Err(SetupError::Discovery);
            }
        }
        let redirect = RedirectUrl::new(format!("{}/auth/sso/callback", config.origin))
            .map_err(|_| SetupError::Config("RAPID_PUBLIC_ORIGIN"))?;
        let client = CoreClient::from_provider_metadata(
            metadata,
            ClientId::new(config.client.0),
            Some(config.client.1),
        )
        .set_redirect_uri(redirect);
        Ok(Self {
            client,
            http,
            issuer: config.issuer,
            subjects: config.subjects,
        })
    }

    async fn exchange(&self, pending: &Pending, code: String) -> Result<Identity, StatusCode> {
        let tokens = self
            .client
            .exchange_code(AuthorizationCode::new(code))
            .map_err(|_| StatusCode::BAD_GATEWAY)?
            .set_pkce_verifier(PkceCodeVerifier::new(pending.verifier.secret().clone()))
            .request_async(&self.http)
            .await
            .map_err(|_| StatusCode::UNAUTHORIZED)?;
        let verifier = self
            .client
            .id_token_verifier()
            .set_allowed_algs([CoreJwsSigningAlgorithm::RsaSsaPkcs1V15Sha256]);
        let claims = tokens
            .id_token()
            .ok_or(StatusCode::UNAUTHORIZED)?
            .claims(&verifier, &pending.nonce)
            .map_err(|_| StatusCode::UNAUTHORIZED)?;
        let subject = claims.subject().as_str();
        if !self.subjects.contains(subject) {
            return Err(StatusCode::FORBIDDEN);
        }
        Ok(Identity {
            issuer: claims.issuer().as_str().to_owned(),
            subject: subject.to_owned(),
        })
    }
}

/// Protect all routes except probes and robots.txt. Mount only once, at the root.
pub async fn protect(app: Router, mut config: Config) -> Result<Router, SetupError> {
    let origin = endpoint(&config.origin, "RAPID_PUBLIC_ORIGIN")?;
    if origin.path() != "/" {
        return Err(SetupError::Config("RAPID_PUBLIC_ORIGIN"));
    }
    if config.client.0.trim().is_empty() {
        return Err(SetupError::Config("RAPID_OIDC_CLIENT_ID"));
    }
    if config.client.1.secret().trim().is_empty() {
        return Err(SetupError::Config("RAPID_OIDC_CLIENT_SECRET"));
    }
    config.origin = origin.origin().ascii_serialization();
    let service = Arc::new(Service {
        origin: config.origin.clone(),
        provider: Provider::discover(config).await?,
        pending: Cache::builder()
            .max_capacity(4096)
            .time_to_live(Duration::from_secs(300))
            .build(),
        sessions: Cache::builder()
            .max_capacity(16384)
            .time_to_live(Duration::from_secs(8 * 3600))
            .build(),
    });
    let public = Router::new()
        .route("/auth/sso/login", get(login))
        .route("/auth/sso/callback", get(callback))
        .with_state(service.clone());
    Ok(app
        .route(
            "/auth/me",
            get(|Extension(user): Extension<Identity>| async { Json(user) }),
        )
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
    let name = service.cookie("session", String::new());
    let Some(user) = jar
        .get(name.name())
        .and_then(|id| service.sessions.get(id.value()))
    else {
        return StatusCode::UNAUTHORIZED.into_response();
    };
    if !req.method().is_safe() && !same_origin(req.headers(), &service.origin) {
        return StatusCode::FORBIDDEN.into_response();
    }
    req.extensions_mut().insert(user);
    next.run(req).await
}

fn same_origin(headers: &HeaderMap, origin: &str) -> bool {
    headers
        .get(header::ORIGIN)
        .is_some_and(|value| value == origin)
}

async fn login(State(service): State<Arc<Service>>, jar: CookieJar) -> impl IntoResponse {
    let (challenge, verifier) = PkceCodeChallenge::new_random_sha256();
    let (url, state, nonce) = service
        .provider
        .client
        .authorize_url(
            CoreAuthenticationFlow::AuthorizationCode,
            CsrfToken::new_random,
            Nonce::new_random,
        )
        .set_pkce_challenge(challenge)
        .url();
    // The browser binding never travels to the identity provider.
    let binding = CsrfToken::new_random().secret().clone();
    service.pending.insert(
        binding.clone(),
        Arc::new(Pending {
            state,
            nonce,
            verifier,
        }),
    );
    (
        jar.add(service.cookie("flow", binding)),
        Redirect::to(url.as_str()),
    )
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
    let flow = service.cookie("flow", String::new());
    let binding = jar.get(flow.name()).ok_or(StatusCode::BAD_REQUEST)?;
    let pending = service
        .pending
        .remove(binding.value())
        .ok_or(StatusCode::BAD_REQUEST)?;
    if pending.state != CsrfToken::new(query.state)
        || query.code.is_empty()
        || query.iss.is_some_and(|iss| iss != service.provider.issuer)
    {
        return Err(StatusCode::BAD_REQUEST);
    }
    let user = service.provider.exchange(&pending, query.code).await?;
    service.invalidate(&jar);
    let id = CsrfToken::new_random().secret().clone();
    service.sessions.insert(id.clone(), user);
    Ok((
        jar.remove(flow).add(service.cookie("session", id)),
        Redirect::to("/"),
    ))
}

async fn logout(State(service): State<Arc<Service>>, jar: CookieJar) -> impl IntoResponse {
    service.invalidate(&jar);
    (
        jar.remove(service.cookie("session", String::new())),
        StatusCode::NO_CONTENT,
    )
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
            "https://a@example.org",
            "https://example.org/#abc",
            "https://example.org/?a=b",
            "file:///test",
        ] {
            assert!(endpoint(url, "issuer").is_err(), "{url}");
        }
    }

    #[tokio::test]
    async fn reject_empty_allowlist_and_bad_origins_before_discovery() {
        for origin in ["https://app.example.org/path", "http://localhost:5000"] {
            let config = Config {
                origin: origin.to_owned(),
                issuer: "https://sso.example.org".to_owned(),
                client: (
                    "project".into(),
                    ClientSecret::new(CsrfToken::new_random().secret().clone()),
                ),
                subjects: BTreeSet::new(),
            };
            assert!(matches!(
                protect(Router::new(), config).await,
                Err(SetupError::Config(_))
            ));
        }
    }
}
