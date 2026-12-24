//! One-time browser sign-in. The client holds the proof and the browser
//! holds the provider state. Neither alone can obtain a session.

use super::{Cloud, Error, Person, Result, existing, issue};
use crate::{
    VerifiedIdentity,
    identity::{random_token, secret_hash_hex},
};
use axum::{
    Json,
    extract::{Path, Query, State},
    http::StatusCode,
    response::{IntoResponse, Redirect, Response},
};
use clumsies_memory::{
    Id,
    sync::{BrowserRequest, BrowserSignIn, Provider, Redemption},
};
use openidconnect::PkceCodeChallenge;
use serde::Deserialize;
use sqlx::PgConnection;

/// Match both the initiating request and callback to a configured provider.
///
/// # Errors
/// Rejects methods that are not available on this service.
fn selected(cloud: &Cloud, name: Provider) -> Result<&dyn crate::IdentityProvider> {
    match name {
        Provider::Google => cloud.methods.google.as_deref(),
        Provider::Github => cloud.methods.github.as_deref(),
    }
    .ok_or(Error::Forbidden)
}

/// Start authorization without sending the desktop secret through the browser.
///
/// # Errors
/// Fails if browser login is disabled or the challenge cannot be persisted.
pub(super) async fn start(
    State(cloud): State<Cloud>,
    Json(body): Json<BrowserRequest>,
) -> Result<Json<BrowserSignIn>> {
    if body.port < 1024 {
        return Err(Error::Input);
    }
    let provider = selected(&cloud, body.provider)?;
    let (challenge, verifier) = PkceCodeChallenge::new_random_sha256();
    let state = random_token();
    let nonce = random_token();
    let proof = random_token();
    let id = Id::new_v4();
    let url = provider.authorization_url(&state, &nonce, challenge, None)?;
    let mut connection =
        crate::app::metrics::acquire_personal_connection(&cloud.pool, "session").await?;
    let mut tx = sqlx::Connection::begin(&mut *connection).await?;
    sqlx::query("SELECT pg_advisory_xact_lock(41020004)")
        .execute(&mut *tx)
        .await?;
    sqlx::query("DELETE FROM personal.signins WHERE expires_at<=now()")
        .execute(&mut *tx)
        .await?;
    if sqlx::query_scalar::<_, i64>("SELECT count(*) FROM personal.signins")
        .fetch_one(&mut *tx)
        .await?
        >= 4096
    {
        return Err(Error::Busy);
    }
    sqlx::query(
        "INSERT INTO personal.signins(id,state_hash,proof_hash,nonce,verifier,provider,port,expires_at)
         VALUES ($1,$2,$3,$4,$5,$6,$7,now()+interval '5 minutes')",
    )
    .bind(id)
    .bind(secret_hash_hex(&state))
    .bind(secret_hash_hex(&proof))
    .bind(nonce)
    .bind(verifier.secret())
    .bind(body.provider.name())
    .bind(i32::from(body.port))
    .execute(&mut *tx)
    .await?;
    tx.commit().await?;
    Ok(Json(BrowserSignIn { id, url, proof }))
}

/// Authorization response received at the registered redirect URI.
#[derive(Deserialize)]
pub(super) struct Callback {
    /// Server-generated anti-forgery token.
    state: String,
    /// Absent if the browser cancelled.
    code: Option<String>,
}

/// Render a user-readable status. Only the polling desktop can redeem a
/// credential. No callback data, provider error or personal detail is echoed.
pub(super) async fn callback(
    State(cloud): State<Cloud>,
    Path(name): Path<Provider>,
    Query(response): Query<Callback>,
) -> Response {
    let (status, message) = match accept(&cloud, name, response).await {
        Ok(location) => return Redirect::to(&location).into_response(),
        Err(Error::Unavailable | Error::Busy) => (
            StatusCode::SERVICE_UNAVAILABLE,
            "登录服务暂时不可用，请稍后在客户端重试。",
        ),
        Err(_) => (
            StatusCode::UNAUTHORIZED,
            "登录未完成或链接已失效，请返回客户端重新登录。",
        ),
    };
    (status, message).into_response()
}

/// Claim the state before contacting the provider. Do not hold a pool slot
/// while waiting on the remote code exchange.
///
/// # Errors
/// Rejects stale states, unsuccessful exchanges, disabled accounts and
/// invalid redirects. A failed transaction leaves no new session.
async fn accept(cloud: &Cloud, name: Provider, response: Callback) -> Result<String> {
    let provider = selected(cloud, name)?;
    let (id, nonce, verifier, port): (Id, String, String, i32) = sqlx::query_as(
        "UPDATE personal.signins SET claimed=true
         WHERE state_hash=$1 AND provider=$2 AND NOT claimed AND expires_at>now()
         RETURNING id,nonce,verifier,port",
    )
    .bind(secret_hash_hex(&response.state))
    .bind(name.name())
    .fetch_optional(&cloud.pool)
    .await?
    .ok_or(Error::Unauthorized)?;
    let receipt = random_token();
    let result = async {
        let code = response.code.ok_or(Error::Unauthorized)?;
        let identity = provider.exchange_code(&code, &nonce, &verifier).await?;
        if identity.subject.is_empty() || identity.issuer.is_empty() {
            return Err(Error::Unauthorized);
        }
        let mut connection =
            crate::app::metrics::acquire_personal_connection(&cloud.pool, "session").await?;
        let mut tx = sqlx::Connection::begin(&mut *connection).await?;
        let owner = resolve(cloud, &mut tx, identity).await?;
        let saved = sqlx::query(
            "UPDATE personal.signins SET account=$1,verifier='',nonce='',receipt_hash=$3
             WHERE id=$2 AND expires_at>now()",
        )
        .bind(owner)
        .bind(id)
        .bind(secret_hash_hex(&receipt))
        .execute(&mut *tx)
        .await?;
        if saved.rows_affected() != 1 {
            return Err(Error::Unauthorized);
        }
        tx.commit().await?;
        Ok(format!(
            "http://127.0.0.1:{port}/clumsies/{id}?receipt={receipt}"
        ))
    }
    .await;
    if let Err(error) = &result {
        let reason = match error {
            Error::Forbidden => "forbidden",
            Error::Unavailable | Error::Busy => "unavailable",
            _ => "unauthorized",
        };
        sqlx::query(
            "UPDATE personal.signins SET failed=true,failure_code=$2,verifier='',nonce=''
             WHERE id=$1",
        )
        .bind(id)
        .bind(reason)
        .execute(&cloud.pool)
        .await?;
    }
    result
}

/// Resolve by issuer and subject only. Email and display name are mutable.
/// An internal unique label cannot collide with a password account name.
///
/// # Errors
/// Rejects disabled identities or a failed binding transaction.
async fn resolve(cloud: &Cloud, db: &mut PgConnection, identity: VerifiedIdentity) -> Result<Id> {
    let VerifiedIdentity {
        issuer, subject, ..
    } = identity;
    sqlx::query("SELECT pg_advisory_xact_lock(hashtextextended($1,42))")
        .bind(format!("{issuer}/{subject}"))
        .execute(&mut *db)
        .await?;
    if cloud.existing_identities {
        let previous: Option<(String, Option<String>, String)> = sqlx::query_as(
            "SELECT u.user_id,u.username,u.status FROM public.external_identities i
             JOIN public.users u USING(user_id)
             WHERE i.issuer=$1 AND i.subject=$2 AND i.protocol='oidc' FOR SHARE",
        )
        .bind(&issuer)
        .bind(&subject)
        .fetch_optional(&mut *db)
        .await?;
        if let Some((id, name, status)) = previous {
            if status != "active" {
                return Err(Error::Unauthorized);
            }
            let name = name.unwrap_or_else(|| format!("user@{id}"));
            return Ok(existing(db, &id, &name).await?.id);
        }
    }
    if let Some(owner) =
        sqlx::query_scalar("SELECT account FROM personal.identities WHERE issuer=$1 AND subject=$2")
            .bind(&issuer)
            .bind(&subject)
            .fetch_optional(&mut *db)
            .await?
    {
        return Ok(owner);
    }
    let owner = Id::new_v4();
    sqlx::query("INSERT INTO personal.accounts(id,username) VALUES ($1,$2)")
        .bind(owner)
        .bind(format!(
            "{}@{}",
            identity
                .display_name
                .as_deref()
                .unwrap_or("Clumsies")
                .chars()
                .take(40)
                .collect::<String>(),
            owner.simple()
        ))
        .execute(&mut *db)
        .await?;
    sqlx::query("INSERT INTO personal.identities(issuer,subject,account) VALUES ($1,$2,$3)")
        .bind(issuer)
        .bind(subject)
        .bind(owner)
        .execute(db)
        .await?;
    Ok(owner)
}

/// A pending sign-in has no token. Issuance and consumption are atomic.
///
/// # Errors
/// Rejects wrong or spent proofs and failed, expired or unpersistable sessions.
pub(super) async fn redeem(
    State(cloud): State<Cloud>,
    Json(body): Json<Redemption>,
) -> Result<Response> {
    let mut connection =
        crate::app::metrics::acquire_personal_connection(&cloud.pool, "session").await?;
    let mut tx = sqlx::Connection::begin(&mut *connection).await?;
    let (failed, outcome, owner, receipt): (bool, Option<String>, Option<Id>, Option<String>) =
        sqlx::query_as(
            "SELECT failed,failure_code,account,receipt_hash FROM personal.signins
         WHERE id=$1 AND proof_hash=$2 AND expires_at>now() FOR UPDATE",
        )
        .bind(body.id)
        .bind(secret_hash_hex(&body.proof))
        .fetch_optional(&mut *tx)
        .await?
        .ok_or(Error::Unauthorized)?;
    if failed {
        return Err(match outcome.as_deref() {
            Some("forbidden") => Error::Forbidden,
            Some("unavailable") => Error::Unavailable,
            _ => Error::Unauthorized,
        });
    }
    let Some(id) = owner else {
        return Ok(StatusCode::ACCEPTED.into_response());
    };
    let Some(local) = body.receipt else {
        return Ok(StatusCode::ACCEPTED.into_response());
    };
    if receipt.as_deref() != Some(secret_hash_hex(&local).as_str()) {
        return Err(Error::Unauthorized);
    }
    let name: String = sqlx::query_scalar("SELECT username FROM personal.accounts WHERE id=$1")
        .bind(id)
        .fetch_one(&mut *tx)
        .await?;
    sqlx::query("DELETE FROM personal.signins WHERE id=$1")
        .bind(body.id)
        .execute(&mut *tx)
        .await?;
    let session = issue(
        &mut tx,
        Person {
            id,
            name: name
                .strip_suffix(&format!("@{}", id.simple()))
                .unwrap_or(&name)
                .to_owned(),
        },
    )
    .await?;
    tx.commit().await?;
    Ok(Json(session).into_response())
}
