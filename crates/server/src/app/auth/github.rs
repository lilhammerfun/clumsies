//! GitHub OAuth uses the authenticated user's permanent numeric ID. No
//! private email, organization or repository permissions are requested.
use super::{AuthError, IdentityProvider, VerifiedIdentity};
use openidconnect::PkceCodeChallenge;
use reqwest::Client;
use serde::Deserialize;
use std::time::Duration;
use url::Url;

/// GitHub web application credentials, held only on the server.
pub struct GitHub {
    /// OAuth client identifier.
    id: String,
    /// Private credential used for code exchange.
    secret: String,
    /// Registered Clumsies callback URL.
    callback: String,
    /// HTTP client with bounded requests and no redirect forwarding.
    client: Client,
    /// OAuth authorization and exchange origin.
    web: String,
    /// Authenticated user endpoint.
    user: String,
}

impl GitHub {
    /// Use GitHub's public OAuth and profile endpoints.
    ///
    /// # Errors
    /// Reports failure to initialize the TLS transport.
    pub fn new(id: String, secret: String, callback: String) -> Result<Self, AuthError> {
        let client = Client::builder()
            .user_agent("Clumsies")
            .redirect(reqwest::redirect::Policy::none())
            .timeout(Duration::from_secs(12))
            .build()
            .map_err(|_| AuthError::Configuration("GitHub client".into()))?;
        Ok(Self {
            id,
            secret,
            callback,
            client,
            web: "https://github.com".into(),
            user: "https://api.github.com/user".into(),
        })
    }

    /// Only used with a local callback and dummy credentials for offline tests.
    ///
    /// # Errors
    /// Reports failure to initialize the test transport.
    pub fn local(port: u16, callback: String) -> Result<Self, AuthError> {
        let mut provider = Self::new("local".into(), "local".into(), callback)?;
        provider.web = format!("http://127.0.0.1:{port}");
        provider.user = format!("{}/user", provider.web);
        Ok(provider)
    }
}

/// Only the token is needed for a single profile request.
#[derive(Deserialize)]
struct Access {
    /// Short-lived credential, never sent to Clumsies clients.
    access_token: String,
}

/// GitHub returns the account ID independently of the mutable login.
#[derive(Deserialize)]
struct User {
    /// Stable GitHub account number.
    id: u64,
    /// Public handle for display.
    login: String,
}

#[async_trait::async_trait]
impl IdentityProvider for GitHub {
    fn authorization_url(
        &self,
        state: &str,
        _nonce: &str,
        challenge: PkceCodeChallenge,
        _hint: Option<&str>,
    ) -> Result<String, AuthError> {
        let mut url = Url::parse(&format!("{}/login/oauth/authorize", self.web))
            .map_err(|_| AuthError::Configuration("GitHub origin".into()))?;
        url.query_pairs_mut()
            .append_pair("client_id", &self.id)
            .append_pair("redirect_uri", &self.callback)
            .append_pair("scope", "")
            .append_pair("state", state)
            .append_pair("code_challenge", challenge.as_str())
            .append_pair("code_challenge_method", "S256");
        Ok(url.into())
    }
    async fn exchange_code(
        &self,
        code: &str,
        _nonce: &str,
        verifier: &str,
    ) -> Result<VerifiedIdentity, AuthError> {
        let access: Access = self
            .client
            .post(format!("{}/login/oauth/access_token", self.web))
            .header("Accept", "application/json")
            .form(&[
                ("client_id", self.id.as_str()),
                ("client_secret", &self.secret),
                ("code", code),
                ("code_verifier", verifier),
                ("redirect_uri", &self.callback),
            ])
            .send()
            .await
            .and_then(reqwest::Response::error_for_status)
            .map_err(|_| AuthError::ProviderUnavailable("GitHub token".into()))?
            .json()
            .await
            .map_err(|_| AuthError::ProviderCodeExchangeFailed("GitHub".into()))?;
        if access.access_token.is_empty() {
            return Err(AuthError::ProviderInvalid("empty token".into()));
        }
        let user: User = self
            .client
            .get(&self.user)
            .bearer_auth(access.access_token)
            .send()
            .await
            .and_then(reqwest::Response::error_for_status)
            .map_err(|_| AuthError::ProviderUnavailable("GitHub profile".into()))?
            .json()
            .await
            .map_err(|_| AuthError::ProviderInvalid("GitHub profile".into()))?;
        if user.id == 0 || user.login.trim().is_empty() {
            return Err(AuthError::ProviderInvalid("GitHub ID".into()));
        }
        Ok(VerifiedIdentity {
            issuer: self.web.clone(),
            subject: user.id.to_string(),
            display_name: Some(user.login),
        })
    }
}
