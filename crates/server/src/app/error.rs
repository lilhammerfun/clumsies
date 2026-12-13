//! Only stable public codes cross the network. Database errors can include
//! usernames, body text or connection settings and never enter a response.
use super::auth::AuthError;
use axum::{
    Json,
    http::StatusCode,
    response::{IntoResponse, Response},
};
use serde_json::json;

/// Handler failure translated into an HTTP status and client action.
#[derive(Debug)]
pub(super) enum Error {
    /// Bad input without revealing its contents.
    Input,
    /// Invalid, expired or disabled credentials.
    Unauthorized,
    /// Deployment policy disallows an authentication method.
    Forbidden,
    /// Registration name is reserved.
    NameTaken,
    /// A cursor cannot be applied to this account.
    Cursor,
    /// A serialized request cannot be completed now.
    Busy,
    /// Database, provider or encoding fault.
    Unavailable,
}
/// Result shared among authenticated handlers.
pub(super) type Result<T> = std::result::Result<T, Error>;

impl From<sqlx::Error> for Error {
    fn from(value: sqlx::Error) -> Self {
        if let Some(code) = value.as_database_error().and_then(|e| e.code()) {
            tracing::error!(sqlstate=%code,"personal storage request failed");
        } else {
            tracing::error!("personal storage unavailable");
        }
        Self::Unavailable
    }
}
impl From<AuthError> for Error {
    fn from(value: AuthError) -> Self {
        match value {
            AuthError::InvalidRequest(_) => Self::Input,
            AuthError::RateLimited => Self::Busy,
            AuthError::ProviderInvalid(_)
            | AuthError::ProviderCodeExchangeFailed(_)
            | AuthError::EmailNotVerified => Self::Unauthorized,
            _ => Self::Unavailable,
        }
    }
}
impl IntoResponse for Error {
    fn into_response(self) -> Response {
        let (status, code) = match self {
            Self::Input => (StatusCode::BAD_REQUEST, "invalid"),
            Self::Unauthorized => (StatusCode::UNAUTHORIZED, "unauthorized"),
            Self::Forbidden => (StatusCode::FORBIDDEN, "forbidden"),
            Self::NameTaken => (StatusCode::CONFLICT, "name_taken"),
            Self::Cursor => (StatusCode::CONFLICT, "cursor"),
            Self::Busy => (StatusCode::TOO_MANY_REQUESTS, "rate_limited"),
            Self::Unavailable => (StatusCode::SERVICE_UNAVAILABLE, "unavailable"),
        };
        tracing::warn!(code, "http_error");
        (
            status,
            Json(json!({"code":code, "request_id":super::telemetry::current_request_id()})),
        )
            .into_response()
    }
}
