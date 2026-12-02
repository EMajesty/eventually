use crate::AuthError;
use jsonwebtoken::{Algorithm, DecodingKey, Validation, decode, decode_header, jwk::JwkSet};
use serde::{Deserialize, Serialize};
use url::Url;

#[derive(Debug, Clone, Deserialize)]
pub struct Discovery {
    pub issuer: String,
    pub authorization_endpoint: Url,
    pub token_endpoint: Url,
    pub jwks_uri: Url,
    #[serde(default)]
    pub code_challenge_methods_supported: Vec<String>,
}

impl Discovery {
    pub fn validate(&self) -> Result<(), AuthError> {
        if self.issuer != "https://login.eveonline.com/"
            && self.issuer != "https://login.eveonline.com"
            && !self.issuer.starts_with("http://127.0.0.1")
        {
            return Err(AuthError::Validation("unexpected discovery issuer".into()));
        }
        if !self
            .code_challenge_methods_supported
            .iter()
            .any(|x| x == "S256")
        {
            return Err(AuthError::Validation(
                "SSO metadata does not advertise PKCE S256".into(),
            ));
        }
        Ok(())
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct TokenClaims {
    pub sub: String,
    pub name: String,
    pub iss: String,
    pub aud: Vec<String>,
    pub exp: u64,
    #[serde(default)]
    pub scp: ScopeClaim,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[serde(untagged)]
pub enum ScopeClaim {
    One(String),
    Many(Vec<String>),
    #[default]
    Missing,
}

impl TokenClaims {
    pub fn character_id(&self) -> Result<i64, AuthError> {
        self.sub
            .strip_prefix("CHARACTER:EVE:")
            .ok_or_else(|| AuthError::Validation("invalid character subject".into()))?
            .parse()
            .map_err(|_| AuthError::Validation("invalid character identifier".into()))
    }
    #[must_use]
    pub fn scopes(&self) -> Vec<String> {
        match &self.scp {
            ScopeClaim::One(x) => vec![x.clone()],
            ScopeClaim::Many(x) => x.clone(),
            ScopeClaim::Missing => vec![],
        }
    }
}

pub struct TokenValidator {
    http: reqwest::Client,
    discovery: Discovery,
    client_id: String,
}
impl TokenValidator {
    #[must_use]
    pub fn new(http: reqwest::Client, discovery: Discovery, client_id: String) -> Self {
        Self {
            http,
            discovery,
            client_id,
        }
    }
    pub async fn validate(&self, token: &str) -> Result<TokenClaims, AuthError> {
        let header = decode_header(token).map_err(|e| AuthError::Validation(e.to_string()))?;
        if header.alg != Algorithm::RS256 {
            return Err(AuthError::Validation("access token must use RS256".into()));
        }
        let kid = header
            .kid
            .ok_or_else(|| AuthError::Validation("access token has no key id".into()))?;
        let set: JwkSet = self
            .http
            .get(self.discovery.jwks_uri.clone())
            .send()
            .await?
            .error_for_status()?
            .json()
            .await?;
        let jwk = set.find(&kid).ok_or_else(|| {
            AuthError::Validation("signing key not found after JWKS refresh".into())
        })?;
        let key = DecodingKey::from_jwk(jwk).map_err(|e| AuthError::Validation(e.to_string()))?;
        let mut validation = Validation::new(Algorithm::RS256);
        validation.set_issuer(&[self.discovery.issuer.as_str()]);
        validation.set_audience(&[self.client_id.as_str(), "EVE Online"]);
        validation.validate_exp = true;
        let claims = decode::<TokenClaims>(token, &key, &validation)
            .map_err(|e| AuthError::Validation(e.to_string()))?
            .claims;
        if !claims.aud.iter().any(|x| x == &self.client_id)
            || !claims.aud.iter().any(|x| x == "EVE Online")
        {
            return Err(AuthError::Validation(
                "token audience must contain client ID and EVE Online".into(),
            ));
        }
        claims.character_id()?;
        Ok(claims)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn character_subject_is_strict() {
        let mut claims = TokenClaims {
            sub: "CHARACTER:EVE:123".into(),
            name: "Pilot".into(),
            iss: "https://login.eveonline.com/".into(),
            aud: vec!["client".into(), "EVE Online".into()],
            exp: u64::MAX,
            scp: ScopeClaim::One("scope".into()),
        };
        assert_eq!(claims.character_id().unwrap(), 123);
        assert_eq!(claims.scopes(), vec!["scope"]);
        claims.sub = "USER:123".into();
        assert!(claims.character_id().is_err());
    }
    #[test]
    fn discovery_rejects_wrong_issuer_and_missing_s256() {
        let mut value = Discovery {
            issuer: "https://evil.example/".into(),
            authorization_endpoint: Url::parse("https://evil.example/auth").unwrap(),
            token_endpoint: Url::parse("https://evil.example/token").unwrap(),
            jwks_uri: Url::parse("https://evil.example/jwks").unwrap(),
            code_challenge_methods_supported: vec!["S256".into()],
        };
        assert!(value.validate().is_err());
        value.issuer = "https://login.eveonline.com/".into();
        value.code_challenge_methods_supported.clear();
        assert!(value.validate().is_err());
    }
}
