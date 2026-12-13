//! Passwordless sign-in. Only a challenge ID crosses the client boundary
//! before verification. A leaked database does not reveal a six-digit code.
use super::{Cloud, Error, Person, Result, issue};
use crate::identity::secret_hash_hex;
use axum::{Json, extract::State};
use clumsies_memory::{
    Id,
    sync::{EmailChallenge, EmailRequest, EmailVerification, Session},
};
use hmac::{Hmac, Mac};
use serde_json::json;
use sha2::Sha256;
use std::time::Duration;

/// Server-only delivery configuration. No secrets in Debug output.
pub struct Mail {
    /// HTTPS endpoint, or the local development capture server.
    endpoint: String,
    /// Shared transport, without redirects or automatic retries.
    client: reqwest::Client,
    /// Resend bearer credential.
    key: String,
    /// Sender on a verified domain.
    from: String,
    /// Separate key protects OTPs at rest.
    signing: String,
}

impl Mail {
    /// Construct the delivery client with an independent signing secret.
    ///
    /// # Errors
    /// Rejects missing credentials, a short signing key and TLS setup failures.
    pub fn new(
        key: String,
        from: String,
        signing: String,
    ) -> std::result::Result<Self, crate::AuthError> {
        if key.is_empty() || from.is_empty() || signing.len() < 32 || key == signing {
            return Err(crate::AuthError::Configuration(
                "invalid mail settings".into(),
            ));
        }
        let client = reqwest::Client::builder()
            .redirect(reqwest::redirect::Policy::none())
            .retry(reqwest::retry::never())
            .timeout(Duration::from_secs(10))
            .build()
            .map_err(|_| crate::AuthError::Configuration("mail transport".into()))?;
        Ok(Self {
            client,
            key,
            from,
            signing,
            endpoint: "https://api.resend.com/emails".into(),
        })
    }

    /// Capture messages on a developer's machine without using a Resend key.
    ///
    /// # Errors
    /// Fails if the local transport cannot be initialized.
    pub fn local(port: u16) -> std::result::Result<Self, crate::AuthError> {
        let mut mail = Self::new(
            "local".into(),
            "dev@clumsies.test".into(),
            crate::identity::random_token(),
        )?;
        mail.endpoint = format!("http://127.0.0.1:{port}/emails");
        Ok(mail)
    }

    /// Bind a code to exactly one request, including after a resend.
    ///
    /// # Errors
    /// Rejects an invalid signing key.
    fn mac(&self, id: Id, code: &str) -> Result<Hmac<Sha256>> {
        let mut mac = Hmac::<Sha256>::new_from_slice(self.signing.as_bytes())
            .map_err(|_| Error::Unavailable)?;
        mac.update(id.as_bytes());
        mac.update(code.as_bytes());
        Ok(mac)
    }
}

/// Accept one mailbox only, excluding Resend display names and address lists.
///
/// # Errors
/// Rejects malformed local parts and DNS labels.
fn normalize(raw: &str) -> Result<String> {
    let email = raw.trim().to_ascii_lowercase();
    let (local, domain) = email.split_once('@').ok_or(Error::Input)?;
    if email.len() > 254
        || local.is_empty()
        || local.len() > 64
        || local.starts_with('.')
        || local.ends_with('.')
        || local.contains("..")
        || !local
            .bytes()
            .all(|c| c.is_ascii_alphanumeric() || b".!#$%&'*+-/=?^_\x60{|}~".contains(&c))
        || !domain.contains('.')
        || domain.split('.').any(|label| {
            label.is_empty()
                || label.len() > 63
                || label.starts_with('-')
                || label.ends_with('-')
                || !label
                    .bytes()
                    .all(|c| c.is_ascii_alphanumeric() || c == b'-')
        })
    {
        return Err(Error::Input);
    }
    Ok(email)
}

/// Reserve the recipient cooldown and delivery budget across all replicas.
///
/// # Errors
/// Returns rate limits before contacting Resend. Failed sends cannot be redeemed.
pub(super) async fn send(
    State(cloud): State<Cloud>,
    Json(body): Json<EmailRequest>,
) -> Result<Json<EmailChallenge>> {
    let mail = cloud.methods.mail.as_ref().ok_or(Error::Forbidden)?;
    let email = normalize(&body.email)?;
    let id = Id::new_v4();
    let code = format!("{:06}", rand::random_range(0..1_000_000));
    let digest = mail.mac(id, &code)?.finalize().into_bytes().to_vec();
    let recipient = secret_hash_hex(&email);
    let mut tx = cloud.pool.begin().await?;
    sqlx::query("SELECT pg_advisory_xact_lock(41020003)")
        .execute(&mut *tx)
        .await?;
    sqlx::query("DELETE FROM personal.email_sends WHERE sent_at <= now()-interval '1 hour'")
        .execute(&mut *tx)
        .await?;
    let (minute, hour, total): (i64, i64, i64) = sqlx::query_as(
        "SELECT count(*) FILTER (WHERE recipient=$1 AND sent_at>now()-interval '60 seconds'),
                count(*) FILTER (WHERE recipient=$1),
                count(*) FILTER (WHERE sent_at>now()-interval '1 minute')
         FROM personal.email_sends",
    )
    .bind(&recipient)
    .fetch_one(&mut *tx)
    .await?;
    if minute > 0 || hour >= 5 || total >= 60 {
        return Err(Error::Busy);
    }
    sqlx::query("INSERT INTO personal.email_sends(recipient) VALUES ($1)")
        .bind(recipient)
        .execute(&mut *tx)
        .await?;
    sqlx::query("DELETE FROM personal.email_codes WHERE expires_at<=now() OR email=$1")
        .bind(&email)
        .execute(&mut *tx)
        .await?;
    sqlx::query(
        "INSERT INTO personal.email_codes(id,email,digest,expires_at)
         VALUES ($1,$2,$3,now()+interval '10 minutes')",
    )
    .bind(id)
    .bind(&email)
    .bind(digest)
    .execute(&mut *tx)
    .await?;
    tx.commit().await?;
    let text = format!(
        "你的 Clumsies 登录验证码是 {code}，10 分钟内有效。请勿转发。若非本人操作，请忽略这封邮件。"
    );
    let result = mail
        .client
        .post(&mail.endpoint)
        .bearer_auth(&mail.key)
        .json(&json!({
            "from": mail.from,
            "to": [email],
            "subject": "Clumsies 登录验证码",
            "text": text,
        }))
        .send()
        .await;
    if !result.is_ok_and(|r| r.status().is_success()) {
        sqlx::query("DELETE FROM personal.email_codes WHERE id=$1")
            .bind(id)
            .execute(&cloud.pool)
            .await?;
        tracing::warn!("email delivery failed");
        return Err(Error::Unavailable);
    }
    Ok(Json(EmailChallenge {
        id,
        resend_after: 60,
    }))
}

/// Count failures even on rejection and consume a valid code exactly once.
/// The unique username is a canonical email, outside the old password alphabet.
///
/// # Errors
/// Rejects stale, malformed, exhausted or replayed codes.
pub(super) async fn verify(
    State(cloud): State<Cloud>,
    Json(body): Json<EmailVerification>,
) -> Result<Json<Session>> {
    let mail = cloud.methods.mail.as_ref().ok_or(Error::Forbidden)?;
    if body.code.len() != 6 || !body.code.bytes().all(|c| c.is_ascii_digit()) {
        return Err(Error::Input);
    }
    let mut tx = cloud.pool.begin().await?;
    let (name, digest): (String, Vec<u8>) = sqlx::query_as(
        "UPDATE personal.email_codes SET attempts=attempts+1
         WHERE id=$1 AND expires_at>now() AND attempts<5 RETURNING email,digest",
    )
    .bind(body.id)
    .fetch_optional(&mut *tx)
    .await?
    .ok_or(Error::Unauthorized)?;
    if mail
        .mac(body.id, &body.code)?
        .verify_slice(&digest)
        .is_err()
    {
        tx.commit().await?;
        return Err(Error::Unauthorized);
    }
    sqlx::query("DELETE FROM personal.email_codes WHERE id=$1")
        .bind(body.id)
        .execute(&mut *tx)
        .await?;
    let id: Id = sqlx::query_scalar(
        "INSERT INTO personal.accounts(id,username,email) VALUES($1,$2,$2)
          ON CONFLICT(email) DO UPDATE SET email=excluded.email RETURNING id",
    )
    .bind(Id::new_v4())
    .bind(&name)
    .fetch_one(&mut *tx)
    .await?;
    let session = issue(&mut tx, Person { id, name }).await?;
    tx.commit().await?;
    Ok(Json(session))
}
