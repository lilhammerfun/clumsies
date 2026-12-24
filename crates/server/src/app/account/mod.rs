//! Sign-in is independent of any project, membership or installation setup.
//! Only verified identities can be linked to a previously registered person.

mod browser;
pub(crate) mod email;
#[cfg(test)]
mod tests;

use super::{
    Cloud,
    error::{Error, Result},
};
use crate::identity::{random_token, secret_hash_hex};
use axum::{
    Json, Router,
    extract::{DefaultBodyLimit, State},
    http::{HeaderMap, StatusCode, header::AUTHORIZATION},
    routing::{get, post},
};
use clumsies_memory::{
    Id,
    sync::{Methods, Session},
};
use sqlx::PgConnection;

/// Assemble the identity routes with a small body limit for credentials.
pub(super) fn router() -> Router<Cloud> {
    Router::new()
        .route("/v1/session/methods", get(methods))
        .route("/v1/session/email/send", post(email::send))
        .route("/v1/session/email/verify", post(email::verify))
        .route("/v1/session/logout", post(logout))
        .route("/v1/session/browser", post(browser::start))
        .route("/v1/session/redeem", post(browser::redeem))
        .route("/api/auth/{provider}/callback", get(browser::callback))
        .layer(DefaultBodyLimit::max(8192))
}

/// A validated identity with no memory records attached.
struct Person {
    /// Stable key scoped to this cloud.
    id: Id,
    /// Name or provider-supplied display label.
    name: String,
}

/// Only advertise configured providers. No keys reach the client.
async fn methods(State(cloud): State<Cloud>) -> Json<Methods> {
    Json(Methods {
        email: cloud.methods.mail.is_some(),
        google: cloud.methods.google.is_some(),
        github: cloud.methods.github.is_some(),
    })
}

/// Bind by verified prior user identifier. A name collision is never a
/// reason to attach another identity or merge any memory.
///
/// # Errors
/// Returns Unauthorized on an identity collision or Unavailable if the account store fails.
async fn existing(conn: &mut PgConnection, old: &str, name: &str) -> Result<Person> {
    sqlx::query(
        "INSERT INTO personal.accounts(id,username,existing_user_id)
         VALUES ($1,$2,$3) ON CONFLICT DO NOTHING",
    )
    .bind(Id::new_v4())
    .bind(name)
    .bind(old)
    .execute(&mut *conn)
    .await?;
    let (id, name) =
        sqlx::query_as("SELECT id,username FROM personal.accounts WHERE existing_user_id=$1")
            .bind(old)
            .fetch_optional(conn)
            .await?
            .ok_or(Error::Unauthorized)?;
    Ok(Person { id, name })
}

/// Issue a revocable, time-limited session. Persist only its token digest.
///
/// # Errors
/// Fails if the token digest cannot be persisted.
async fn issue(conn: &mut PgConnection, person: Person) -> Result<Session> {
    let token = random_token();
    let expires_at = sqlx::query_scalar(
        "INSERT INTO personal.sessions(token_hash,account,expires_at)
         VALUES ($1,$2,now()+interval '30 days')
         RETURNING (extract(epoch FROM expires_at)*1000)::bigint",
    )
    .bind(secret_hash_hex(&token))
    .bind(person.id)
    .fetch_one(conn)
    .await?;
    Ok(Session {
        account: person.id,
        username: person.name,
        token,
        expires_at,
    })
}

/// Reject empty or malformed bearer credentials before touching the pool.
///
/// # Errors
/// Returns Unauthorized for a missing or malformed bearer value.
fn bearer(headers: &HeaderMap) -> Result<String> {
    headers
        .get(AUTHORIZATION)
        .and_then(|v| v.to_str().ok())
        .and_then(|v| v.strip_prefix("Bearer "))
        .filter(|v| v.len() == 64 && v.bytes().all(|b| b.is_ascii_hexdigit()))
        .map(secret_hash_hex)
        .ok_or(Error::Unauthorized)
}

/// Resolve owner from the bearer token and recheck disabled accounts.
///
/// # Errors
/// Rejects expired sessions or disabled owners and fails closed on database errors.
pub(super) async fn authenticate(
    conn: &mut PgConnection,
    headers: &HeaderMap,
    cloud: &Cloud,
) -> Result<Id> {
    let (id, old): (Id, Option<String>) = sqlx::query_as(
        "SELECT s.account,a.existing_user_id FROM personal.sessions s
         JOIN personal.accounts a ON a.id=s.account
         WHERE s.token_hash=$1 AND s.expires_at>now() FOR SHARE OF s",
    )
    .bind(bearer(headers)?)
    .fetch_optional(&mut *conn)
    .await?
    .ok_or(Error::Unauthorized)?;
    if let Some(old) = old
        && (!cloud.existing_users
            || !sqlx::query_scalar::<_, bool>(
                "SELECT EXISTS(SELECT 1 FROM public.users WHERE user_id=$1 AND status='active')",
            )
            .bind(old)
            .fetch_one(conn)
            .await?)
    {
        return Err(Error::Unauthorized);
    }
    Ok(id)
}

/// Repeated sign-out is idempotent and cannot affect another session.
///
/// # Errors
/// Rejects malformed tokens or failure to persist revocation.
async fn logout(State(cloud): State<Cloud>, headers: HeaderMap) -> Result<StatusCode> {
    sqlx::query("DELETE FROM personal.sessions WHERE token_hash=$1")
        .bind(bearer(&headers)?)
        .execute(&cloud.pool)
        .await?;
    Ok(StatusCode::NO_CONTENT)
}
