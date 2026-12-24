//! Clumsies personal cloud. Only the verified account owns a library.

mod app;
mod identity;

pub use app::telemetry::init;
pub use app::{
    Mail, SignIn,
    auth::{AuthError, DiscoveredOidcProvider, GitHub, IdentityProvider, VerifiedIdentity},
    build_app,
};
