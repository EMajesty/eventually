//! Native EVE SSO Authorization Code + PKCE support.
mod callback;
mod credentials;
mod jwt;

pub use callback::{Callback, CallbackListener};
pub use credentials::{CredentialStore, FileCredentialStore, MemoryCredentialStore};
pub use jwt::{Discovery, TokenClaims, TokenValidator};

use oauth2::{CsrfToken, PkceCodeChallenge};
use serde::{Deserialize, Serialize};
use std::{
    fmt,
    sync::Arc,
    time::{Duration, SystemTime},
};
use thiserror::Error;
use tokio::sync::Mutex;
use tokio_util::sync::CancellationToken;
use url::Url;

pub const DEFAULT_DISCOVERY_URL: &str =
    "https://login.eveonline.com/.well-known/oauth-authorization-server";
pub const DEFAULT_REDIRECT_URI: &str = "http://localhost:8765/callback";

#[derive(Debug, Error)]
pub enum AuthError {
    #[error("authentication is not configured: {0}")]
    Configuration(String),
    #[error("callback listener error: {0}")]
    Callback(String),
    #[error("authorization was denied: {0}")]
    Denied(String),
    #[error("authorization state did not match")]
    InvalidState,
    #[error("authorization timed out")]
    Timeout,
    #[error("authorization cancelled")]
    Cancelled,
    #[error("SSO transport error: {0}")]
    Transport(#[from] reqwest::Error),
    #[error("token response was rejected: {0}")]
    Token(String),
    #[error("token validation failed: {0}")]
    Validation(String),
    #[error("credential storage error: {0}")]
    Storage(String),
}

#[derive(Clone, Serialize, Deserialize)]
pub struct CharacterCredential {
    pub character_id: i64,
    pub character_name: String,
    pub access_token: String,
    pub refresh_token: String,
    pub token_type: String,
    pub expires_at: SystemTime,
    pub scopes: Vec<String>,
}

impl fmt::Debug for CharacterCredential {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("CharacterCredential")
            .field("character_id", &self.character_id)
            .field("character_name", &self.character_name)
            .field("access_token", &"[REDACTED]")
            .field("refresh_token", &"[REDACTED]")
            .field("token_type", &self.token_type)
            .field("expires_at", &self.expires_at)
            .field("scopes", &self.scopes)
            .finish()
    }
}

impl CharacterCredential {
    #[must_use]
    pub fn needs_refresh(&self, margin: Duration) -> bool {
        self.expires_at <= SystemTime::now() + margin
    }
}

#[derive(Debug, Clone)]
pub struct AuthConfig {
    pub client_id: String,
    pub redirect_uri: Url,
    pub discovery_url: Url,
    pub scopes: Vec<String>,
    pub timeout: Duration,
}

impl AuthConfig {
    pub fn validate(&self) -> Result<(), AuthError> {
        if self.client_id.trim().is_empty() {
            return Err(AuthError::Configuration("set auth.client_id".into()));
        }
        if self.redirect_uri.scheme() != "http"
            || !matches!(
                self.redirect_uri.host_str(),
                Some("localhost" | "127.0.0.1" | "[::1]")
            )
            || self.redirect_uri.port().is_none()
        {
            return Err(AuthError::Configuration(
                "redirect_uri must be an explicit HTTP loopback URI with a port".into(),
            ));
        }
        if self.redirect_uri.query().is_some() || self.redirect_uri.fragment().is_some() {
            return Err(AuthError::Configuration(
                "redirect_uri cannot contain query or fragment".into(),
            ));
        }
        Ok(())
    }
}

#[derive(Debug, Clone)]
pub struct AuthorizationStart {
    pub url: Url,
    pub state: String,
    verifier: String,
}

#[derive(Debug, Deserialize)]
struct TokenResponse {
    access_token: String,
    refresh_token: String,
    token_type: String,
    expires_in: u64,
}

#[derive(Clone)]
pub struct AuthClient {
    config: AuthConfig,
    http: reqwest::Client,
    discovery: Arc<Mutex<Option<Discovery>>>,
    refresh_locks: Arc<Mutex<std::collections::HashMap<i64, Arc<Mutex<()>>>>>,
}

impl AuthClient {
    pub fn new(config: AuthConfig) -> Result<Self, AuthError> {
        config.validate()?;
        let http = reqwest::Client::builder()
            .redirect(reqwest::redirect::Policy::none())
            .connect_timeout(Duration::from_secs(10))
            .timeout(config.timeout)
            .build()?;
        Ok(Self {
            config,
            http,
            discovery: Arc::new(Mutex::new(None)),
            refresh_locks: Arc::new(Mutex::new(std::collections::HashMap::new())),
        })
    }

    pub async fn discover(&self) -> Result<Discovery, AuthError> {
        if let Some(value) = self.discovery.lock().await.clone() {
            return Ok(value);
        }
        let value: Discovery = self
            .http
            .get(self.config.discovery_url.clone())
            .send()
            .await?
            .error_for_status()?
            .json()
            .await?;
        value.validate()?;
        *self.discovery.lock().await = Some(value.clone());
        Ok(value)
    }

    pub async fn prepare(&self) -> Result<AuthorizationStart, AuthError> {
        let discovery = self.discover().await?;
        let (challenge, verifier) = PkceCodeChallenge::new_random_sha256();
        let state = CsrfToken::new_random();
        let mut url = discovery.authorization_endpoint.clone();
        url.query_pairs_mut()
            .append_pair("response_type", "code")
            .append_pair("client_id", &self.config.client_id)
            .append_pair("redirect_uri", self.config.redirect_uri.as_str())
            .append_pair("scope", &self.config.scopes.join(" "))
            .append_pair("state", state.secret())
            .append_pair("code_challenge", challenge.as_str())
            .append_pair("code_challenge_method", "S256");
        Ok(AuthorizationStart {
            url,
            state: state.secret().to_owned(),
            verifier: verifier.secret().to_owned(),
        })
    }

    pub async fn authorize(
        &self,
        store: &dyn CredentialStore,
        cancel: CancellationToken,
    ) -> Result<CharacterCredential, AuthError> {
        let start = self.prepare().await?;
        let listener = CallbackListener::bind(&self.config.redirect_uri, &start.state).await?;
        let open_result = webbrowser::open(start.url.as_str());
        if open_result.is_err() {
            return Err(AuthError::Callback(format!(
                "browser launch failed; open {}",
                start.url
            )));
        }
        let callback = listener.wait(self.config.timeout, cancel).await?;
        let credential = self.exchange(&callback.code, &start.verifier).await?;
        store.save(&credential).await?;
        store.set_active(Some(credential.character_id)).await?;
        Ok(credential)
    }

    async fn exchange(&self, code: &str, verifier: &str) -> Result<CharacterCredential, AuthError> {
        let discovery = self.discover().await?;
        let response = self
            .http
            .post(discovery.token_endpoint.clone())
            .form(&[
                ("grant_type", "authorization_code"),
                ("code", code),
                ("client_id", self.config.client_id.as_str()),
                ("redirect_uri", self.config.redirect_uri.as_str()),
                ("code_verifier", verifier),
            ])
            .send()
            .await?
            .error_for_status()?;
        self.verified_credential(response.json().await?, &discovery)
            .await
    }

    async fn verified_credential(
        &self,
        token: TokenResponse,
        discovery: &Discovery,
    ) -> Result<CharacterCredential, AuthError> {
        let claims = TokenValidator::new(
            self.http.clone(),
            discovery.clone(),
            self.config.client_id.clone(),
        )
        .validate(&token.access_token)
        .await?;
        let character_id = claims.character_id()?;
        let scopes = claims.scopes();
        Ok(CharacterCredential {
            character_id,
            character_name: claims.name,
            access_token: token.access_token,
            refresh_token: token.refresh_token,
            token_type: token.token_type,
            expires_at: SystemTime::now() + Duration::from_secs(token.expires_in),
            scopes,
        })
    }

    pub async fn refresh(
        &self,
        store: &dyn CredentialStore,
        character_id: i64,
    ) -> Result<CharacterCredential, AuthError> {
        let lock = {
            let mut locks = self.refresh_locks.lock().await;
            Arc::clone(
                locks
                    .entry(character_id)
                    .or_insert_with(|| Arc::new(Mutex::new(()))),
            )
        };
        let _guard = lock.lock().await;
        let current = store
            .load(character_id)
            .await?
            .ok_or_else(|| AuthError::Storage("credential not found".into()))?;
        if !current.needs_refresh(Duration::from_secs(60)) {
            return Ok(current);
        }
        let discovery = self.discover().await?;
        let response = self
            .http
            .post(discovery.token_endpoint.clone())
            .form(&[
                ("grant_type", "refresh_token"),
                ("refresh_token", current.refresh_token.as_str()),
                ("client_id", self.config.client_id.as_str()),
            ])
            .send()
            .await?
            .error_for_status()?;
        let next = self
            .verified_credential(response.json().await?, &discovery)
            .await?;
        if next.character_id != character_id {
            return Err(AuthError::Validation(
                "refreshed token changed character identity".into(),
            ));
        }
        store.save(&next).await?;
        Ok(next)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn pkce_material_is_random_and_urlsafe() {
        let a = CsrfToken::new_random().secret().to_owned();
        let b = CsrfToken::new_random().secret().to_owned();
        assert_ne!(a, b);
        assert!(!a.contains('='));
        let (_, verifier) = PkceCodeChallenge::new_random_sha256();
        assert!(verifier.secret().len() >= 43);
        assert!(!verifier.secret().contains('='));
    }
    #[test]
    fn credential_debug_is_redacted() {
        let c = CharacterCredential {
            character_id: 1,
            character_name: "Pilot".into(),
            access_token: "ACCESS_SECRET".into(),
            refresh_token: "REFRESH_SECRET".into(),
            token_type: "Bearer".into(),
            expires_at: SystemTime::now(),
            scopes: vec![],
        };
        let debug = format!("{c:?}");
        assert!(!debug.contains("ACCESS_SECRET"));
        assert!(!debug.contains("REFRESH_SECRET"));
    }
}
