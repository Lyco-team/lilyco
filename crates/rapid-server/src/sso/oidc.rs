//! OpenID Connect provider with PKCE S256, profile claim extraction,
//! UserInfo synchronization, and Back-Channel Logout 1.0 verification.
use std::{str::FromStr, time::Duration};

use axum::http::StatusCode;
use base64::{Engine as _, engine::general_purpose::URL_SAFE_NO_PAD};
use openidconnect::{
    AuthorizationCode, ClientId, ClientSecret, CsrfToken, EndpointMaybeSet, EndpointNotSet,
    EndpointSet, IssuerUrl, Nonce, OAuth2TokenResponse, PkceCodeChallenge, PkceCodeVerifier,
    RedirectUrl, Scope, TokenResponse,
    core::{
        CoreAuthenticationFlow, CoreClient, CoreIdToken, CoreJwsSigningAlgorithm,
        CoreProviderMetadata,
    },
    reqwest,
};
use serde::Deserialize;
use url::Url;

use super::{Identity, SetupError, endpoint, local, token::now_unix};

type Client = CoreClient<
    EndpointSet,
    EndpointNotSet,
    EndpointNotSet,
    EndpointNotSet,
    EndpointMaybeSet,
    EndpointMaybeSet,
>;

const BACKCHANNEL_LOGOUT_EVENT: &str = "http://schemas.openid.net/event/backchannel-logout";

pub struct OidcSettings {
    pub issuer: String,
    pub origin: String,
    pub client_id: String,
    pub client_secret: ClientSecret,
}

pub struct PendingFlow {
    pub state: CsrfToken,
    pub nonce: Nonce,
    pub verifier: PkceCodeVerifier,
}

pub struct ExchangeOutcome {
    pub identity: Identity,
    pub access_token: Option<String>,
}

pub enum RefreshOutcome {
    Updated(Box<Identity>),
    Revoked,
    Unavailable,
}

pub struct OidcProvider {
    pub issuer: String,
    client: Client,
    http: reqwest::Client,
    userinfo_endpoint: Option<Url>,
}

#[derive(Debug, Deserialize)]
struct UserInfoPayload {
    sub: String,
    #[serde(default)]
    preferred_username: Option<String>,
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

impl OidcProvider {
    pub async fn discover(settings: OidcSettings) -> Result<Self, SetupError> {
        let issuer = endpoint(&settings.issuer, "RAPID_OIDC_ISSUER")?;
        let origin = endpoint(&settings.origin, "RAPID_PUBLIC_ORIGIN")?;
        if issuer.scheme() == "http" && !local(&origin) {
            return Err(SetupError::Config("RAPID_OIDC_ISSUER"));
        }
        let http = reqwest::Client::builder()
            .https_only(issuer.scheme() == "https")
            .redirect(reqwest::redirect::Policy::none())
            .timeout(Duration::from_secs(10))
            .build()
            .map_err(|_| SetupError::Discovery)?;
        let metadata = CoreProviderMetadata::discover_async(
            IssuerUrl::new(settings.issuer.clone()).map_err(|_| SetupError::Discovery)?,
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
            if !valid_provider_url(&issuer, url) {
                return Err(SetupError::Discovery);
            }
        }
        let userinfo_endpoint = metadata
            .userinfo_endpoint()
            .map(|url| url.url().clone())
            .filter(|url| valid_provider_url(&issuer, url));
        let redirect = RedirectUrl::new(format!("{}/auth/sso/callback", settings.origin))
            .map_err(|_| SetupError::Config("RAPID_PUBLIC_ORIGIN"))?;
        let client = CoreClient::from_provider_metadata(
            metadata,
            ClientId::new(settings.client_id),
            Some(settings.client_secret),
        )
        .set_redirect_uri(redirect);
        Ok(Self {
            issuer: settings.issuer,
            client,
            http,
            userinfo_endpoint,
        })
    }

    pub fn has_userinfo(&self) -> bool {
        self.userinfo_endpoint.is_some()
    }

    pub fn start_login(&self) -> (Url, PendingFlow) {
        let (challenge, verifier) = PkceCodeChallenge::new_random_sha256();
        let (url, state, nonce) = self
            .client
            .authorize_url(
                CoreAuthenticationFlow::AuthorizationCode,
                CsrfToken::new_random,
                Nonce::new_random,
            )
            .add_scope(Scope::new("profile".into()))
            .add_scope(Scope::new("email".into()))
            .set_pkce_challenge(challenge)
            .url();
        (
            url,
            PendingFlow {
                state,
                nonce,
                verifier,
            },
        )
    }

    pub async fn exchange(
        &self,
        pending: &PendingFlow,
        code: String,
    ) -> Result<ExchangeOutcome, StatusCode> {
        let tokens = self
            .client
            .exchange_code(AuthorizationCode::new(code))
            .map_err(|_| StatusCode::BAD_GATEWAY)?
            .set_pkce_verifier(PkceCodeVerifier::new(pending.verifier.secret().clone()))
            .request_async(&self.http)
            .await
            .map_err(|_| StatusCode::UNAUTHORIZED)?;
        let verifier = self.client.id_token_verifier().set_allowed_algs([
            CoreJwsSigningAlgorithm::RsaSsaPkcs1V15Sha256,
            CoreJwsSigningAlgorithm::EcdsaP256Sha256,
        ]);
        let claims = tokens
            .id_token()
            .ok_or(StatusCode::UNAUTHORIZED)?
            .claims(&verifier, &pending.nonce)
            .map_err(|_| StatusCode::UNAUTHORIZED)?;
        let mut identity = Identity {
            issuer: claims.issuer().as_str().to_owned(),
            subject: claims.subject().as_str().to_owned(),
            username: clean_opt(claims.preferred_username().map(|v| v.as_str())),
            email: clean_opt(claims.email().map(|v| v.as_str())),
            name: clean_opt(claims.name().and_then(|v| v.get(None)).map(|v| v.as_str())),
            picture: clean_opt(
                claims
                    .picture()
                    .and_then(|v| v.get(None))
                    .map(|v| v.as_str()),
            ),
            plan: None,
            expire_at: None,
            roles: Vec::new(),
            synced_at: None,
        };
        if identity.has_profile() {
            identity.synced_at = Some(now_unix());
        }
        let access_token =
            Some(tokens.access_token().secret().clone()).filter(|token| !token.trim().is_empty());
        if let Some(ref token) = access_token
            && self.userinfo_endpoint.is_some()
        {
            match self.fetch_userinfo(token, &identity.subject).await {
                RefreshOutcome::Updated(enriched) => {
                    identity = identity.merged_with(&enriched);
                }
                RefreshOutcome::Revoked => return Err(StatusCode::UNAUTHORIZED),
                RefreshOutcome::Unavailable => {}
            }
        }
        Ok(ExchangeOutcome {
            identity,
            access_token,
        })
    }

    pub async fn fetch_userinfo(
        &self,
        access_token: &str,
        expected_subject: &str,
    ) -> RefreshOutcome {
        let Some(ref url) = self.userinfo_endpoint else {
            return RefreshOutcome::Unavailable;
        };
        let Ok(response) = self
            .http
            .get(url.clone())
            .bearer_auth(access_token)
            .send()
            .await
        else {
            return RefreshOutcome::Unavailable;
        };
        if matches!(response.status().as_u16(), 401 | 403) {
            return RefreshOutcome::Revoked;
        }
        if !response.status().is_success() {
            return RefreshOutcome::Unavailable;
        }
        let Ok(bytes) = response.bytes().await else {
            return RefreshOutcome::Unavailable;
        };
        let Ok(info) = serde_json::from_slice::<UserInfoPayload>(&bytes) else {
            return RefreshOutcome::Unavailable;
        };
        // OIDC Core §5.3.4: UserInfo sub MUST match the authenticated subject.
        if info.sub != expected_subject {
            return RefreshOutcome::Revoked;
        }
        let mut identity = Identity {
            issuer: self.issuer.clone(),
            subject: info.sub,
            username: clean_opt(
                info.preferred_username
                    .as_deref()
                    .or(info.username.as_deref()),
            ),
            email: clean_opt(info.email.as_deref()),
            name: clean_opt(info.name.as_deref()),
            picture: clean_opt(info.picture.as_deref()),
            plan: clean_opt(info.plan.as_deref()),
            expire_at: info.expire_at,
            roles: clean_roles(info.roles),
            synced_at: Some(now_unix()),
        };
        if !identity.has_profile() {
            identity.synced_at = None;
        }
        RefreshOutcome::Updated(Box::new(identity))
    }

    /// Verify an OpenID Connect Back-Channel Logout 1.0 `logout_token` JWT against
    /// the provider's discovered JWKS and return the revoked subject (`sub`).
    pub fn verify_backchannel_logout(&self, logout_token: &str) -> Result<String, StatusCode> {
        let token = CoreIdToken::from_str(logout_token).map_err(|_| StatusCode::BAD_REQUEST)?;
        let verifier = self.client.id_token_verifier().set_allowed_algs([
            CoreJwsSigningAlgorithm::RsaSsaPkcs1V15Sha256,
            CoreJwsSigningAlgorithm::EcdsaP256Sha256,
        ]);
        let claims = token
            .claims(&verifier, |_nonce: Option<&Nonce>| Ok(()))
            .map_err(|_| StatusCode::BAD_REQUEST)?;
        // Back-Channel Logout 1.0 §2.4: logout_token MUST NOT contain a nonce claim.
        if claims.nonce().is_some() {
            return Err(StatusCode::BAD_REQUEST);
        }
        if !has_backchannel_logout_event(logout_token) {
            return Err(StatusCode::BAD_REQUEST);
        }
        let subject = claims.subject().as_str();
        if subject.trim().is_empty() {
            return Err(StatusCode::BAD_REQUEST);
        }
        Ok(subject.to_owned())
    }
}

fn valid_provider_url(issuer: &Url, url: &Url) -> bool {
    url.scheme() == "https" || (issuer.scheme() == "http" && url.scheme() == "http" && local(url))
}

fn has_backchannel_logout_event(jwt: &str) -> bool {
    let Some(payload) = jwt.split('.').nth(1) else {
        return false;
    };
    let Ok(bytes) = URL_SAFE_NO_PAD.decode(payload) else {
        return false;
    };
    let Ok(value) = serde_json::from_slice::<serde_json::Value>(&bytes) else {
        return false;
    };
    value
        .get("events")
        .and_then(|events| events.as_object())
        .and_then(|events| events.get(BACKCHANNEL_LOGOUT_EVENT))
        .is_some_and(|event| event.is_object())
}

fn clean_opt(value: Option<&str>) -> Option<String> {
    value
        .map(str::trim)
        .filter(|value| !value.is_empty())
        .map(str::to_owned)
}

fn clean_roles(roles: Vec<String>) -> Vec<String> {
    let mut out = Vec::new();
    for role in roles {
        let trimmed = role.trim();
        if !trimmed.is_empty() && !out.iter().any(|existing| existing == trimmed) {
            out.push(trimmed.to_owned());
        }
    }
    out
}
