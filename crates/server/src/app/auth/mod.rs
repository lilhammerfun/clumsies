//! Identity verification using the existing password and OpenID Connect policies.

mod oidc;
pub(crate) mod password;
pub use oidc::{DiscoveredOidcProvider, OidcIdentityProvider};

/// Authentication error before translation to a non-sensitive HTTP response.
#[derive(Debug, thiserror::Error)]
pub enum AuthError {
    /// Argon2 work permits are exhausted.
    #[error("rate limited")]
    RateLimited,
    /// Secret hashing or verification could not run.
    #[error("password service unavailable")]
    PasswordUnavailable,
    /// The provider configuration could not be loaded.
    #[error("invalid identity configuration")]
    Configuration(String),
    /// A name or password violates the input policy.
    #[error("invalid credential format")]
    InvalidRequest(String),
    /// Discovery or a network request failed.
    #[error("identity provider unavailable")]
    ProviderUnavailable(String),
    /// The authorization code could not be redeemed.
    #[error("authorization code rejected")]
    ProviderCodeExchangeFailed(String),
    /// Identity claims failed validation.
    #[error("identity verification failed")]
    ProviderInvalid(String),
    /// Provider did not attest to the email address.
    #[error("email not verified")]
    EmailNotVerified,
}

/// The verified issuer and subject, never an email match, identify an account.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct OidcIdentity {
    /// Validated identity provider issuer.
    pub issuer: String,
    /// Stable subject within the issuer.
    pub subject: String,
    /// Display address returned by the provider.
    pub email: String,
    /// Provider attestation for the address.
    pub email_verified: bool,
    /// Optional display name.
    pub display_name: Option<String>,
    /// Optional public avatar.
    pub avatar_url: Option<String>,
}
