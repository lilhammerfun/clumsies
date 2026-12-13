//! Verified external identities for personal accounts.

mod github;
mod oidc;
pub use github::GitHub;
pub use oidc::{DiscoveredOidcProvider, IdentityProvider};

/// Authentication error before translation to a non-sensitive HTTP response.
#[derive(Debug, thiserror::Error)]
pub enum AuthError {
    /// The provider configuration could not be loaded.
    #[error("invalid identity configuration")]
    Configuration(String),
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
pub struct VerifiedIdentity {
    /// Validated identity provider issuer.
    pub issuer: String,
    /// Stable subject within the issuer.
    pub subject: String,
    /// Optional display name.
    pub display_name: Option<String>,
}
