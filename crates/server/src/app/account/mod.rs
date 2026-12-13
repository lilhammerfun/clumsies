//! Sign-in is independent of any project, membership or installation setup.
//! Only verified identities can be linked to a previously registered person.

mod browser;
#[cfg(test)]
mod tests;

use super::{
    Cloud,
    auth::password,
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
    sync::{Credentials, Session},
};
use sqlx::{PgConnection, PgPool};

/// Assemble the identity routes with a small body limit for credentials.
pub(super) fn router() -> Router<Cloud> {
    Router::new()
        .route("/v1/session/register", post(register))
        .route("/v1/session/login", post(login))
        .route("/v1/session/logout", post(logout))
        .route("/v1/session/oidc", post(browser::start))
        .route("/v1/session/redeem", post(browser::redeem))
        .route("/api/auth/oidc/callback", get(browser::callback))
        .layer(DefaultBodyLimit::max(8192))
}

/// A validated identity with no memory records attached.
struct Person {
    /// Stable key scoped to this cloud.
    id: Id,
    /// Name or provider-supplied display label.
    name: String,
}

/// A short fixed window on the server applies across processes and devices.
///
/// # Errors
/// Returns Busy when the window is full or Unavailable on a counter failure.
async fn check_attempt(pool: &PgPool, name: &str) -> Result<()> {
    let key = secret_hash_hex(name);
    let hits: i32 = sqlx::query_scalar(
        "INSERT INTO personal.attempts AS a (name_hash,hits,until_at)
         VALUES ($1,1,now()+interval '1 minute')
         ON CONFLICT (name_hash) DO UPDATE SET
             hits=CASE WHEN a.until_at<=now() THEN 1 ELSE a.hits+1 END,
             until_at=CASE WHEN a.until_at<=now()
                           THEN now()+interval '1 minute' ELSE a.until_at END
         RETURNING hits",
    )
    .bind(key)
    .fetch_one(pool)
    .await?;
    if hits > 12 {
        return Err(Error::Busy);
    }
    Ok(())
}

/// Reserve existing usernames even when their owners have disabled accounts.
/// Registration must not let another person claim an established identity.
///
/// # Errors
/// Rejects closed registration, invalid credentials, reserved names or storage failures.
async fn register(
    State(cloud): State<Cloud>,
    Json(body): Json<Credentials>,
) -> Result<Json<Session>> {
    if !cloud.passwords || !cloud.registration {
        return Err(Error::Forbidden);
    }
    let name = password::username(&body.username)?;
    check_attempt(&cloud.pool, &name).await?;
    let encoded = password::hash(body.password).await?;
    let mut connection =
        crate::app::metrics::acquire_personal_connection(&cloud.pool, "session").await?;
    let mut tx = sqlx::Connection::begin(&mut *connection).await?;
    if cloud.existing_users
        && sqlx::query_scalar::<_, bool>(
            "SELECT EXISTS(SELECT 1 FROM public.users WHERE username=$1)",
        )
        .bind(&name)
        .fetch_one(&mut *tx)
        .await?
    {
        return Err(Error::NameTaken);
    }
    let id = Id::new_v4();
    let result = sqlx::query(
        "INSERT INTO personal.accounts(id,username,password_hash)
         VALUES ($1,$2,$3) ON CONFLICT DO NOTHING",
    )
    .bind(id)
    .bind(&name)
    .bind(encoded)
    .execute(&mut *tx)
    .await?;
    if result.rows_affected() != 1 {
        return Err(Error::NameTaken);
    }
    let session = issue(&mut tx, Person { id, name }).await?;
    tx.commit().await?;
    Ok(Json(session))
}

/// Verify outside the pool, then recheck the credential version under a row
/// lock. A password change during Argon2 verification invalidates the login.
///
/// # Errors
/// Rejects invalid, disabled or throttled credentials and unavailable verification.
async fn login(State(cloud): State<Cloud>, Json(body): Json<Credentials>) -> Result<Json<Session>> {
    if !cloud.passwords {
        return Err(Error::Forbidden);
    }
    let name = password::username(&body.username)?;
    check_attempt(&cloud.pool, &name).await?;
    let native: Option<(Id, String)> = sqlx::query_as(
        "SELECT id,password_hash FROM personal.accounts
         WHERE username=$1 AND password_hash IS NOT NULL",
    )
    .bind(&name)
    .fetch_optional(&cloud.pool)
    .await?;
    let previous: Option<(String, String)> = if native.is_none() && cloud.existing_passwords {
        sqlx::query_as(
            "SELECT u.user_id,c.password_hash FROM public.users u
             JOIN public.password_credentials c USING(user_id)
             WHERE u.username=$1 AND u.status='active'",
        )
        .bind(&name)
        .fetch_optional(&cloud.pool)
        .await?
    } else {
        None
    };
    let encoded = native
        .as_ref()
        .map(|v| &v.1)
        .or_else(|| previous.as_ref().map(|v| &v.1))
        .map(String::as_str)
        .unwrap_or(&cloud.dummy_hash)
        .to_owned();
    if !password::verify(body.password, encoded).await? {
        return Err(Error::Unauthorized);
    }
    let mut connection =
        crate::app::metrics::acquire_personal_connection(&cloud.pool, "session").await?;
    let mut tx = sqlx::Connection::begin(&mut *connection).await?;
    let person = if let Some((id, hash)) = native {
        sqlx::query_scalar::<_, Id>(
            "SELECT id FROM personal.accounts WHERE id=$1 AND password_hash=$2 FOR SHARE",
        )
        .bind(id)
        .bind(hash)
        .fetch_optional(&mut *tx)
        .await?
        .ok_or(Error::Unauthorized)?;
        Person { id, name }
    } else if let Some((old, hash)) = previous {
        sqlx::query_scalar::<_, String>(
            "SELECT u.user_id FROM public.users u
             JOIN public.password_credentials c USING(user_id)
             WHERE u.user_id=$1 AND u.status='active' AND c.password_hash=$2 FOR SHARE",
        )
        .bind(&old)
        .bind(hash)
        .fetch_optional(&mut *tx)
        .await?
        .ok_or(Error::Unauthorized)?;
        existing(&mut tx, &old, &name).await?
    } else {
        return Err(Error::Unauthorized);
    };
    let session = issue(&mut tx, person).await?;
    tx.commit().await?;
    Ok(Json(session))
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
