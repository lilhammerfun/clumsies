//! Per-account ordering. Concurrent devices can submit disjoint changes,
//! but an optimistic write cannot silently overwrite a competing revision.

mod records;
use super::{
    Cloud, account,
    error::{Error, Result},
};
use axum::{
    Json, Router,
    extract::{DefaultBodyLimit, State},
    http::HeaderMap,
    routing::post,
};
use clumsies_memory::{
    Id,
    record::Document,
    sync::{Acknowledgment, Delta, Exchange, MAX_BATCH_BYTES, PAGE_SIZE},
};
use sqlx::PgConnection;

/// Routes with limits applied before JSON parsing.
pub(super) fn router() -> Router<Cloud> {
    Router::new()
        .route("/v1/sync", post(exchange))
        .layer(DefaultBodyLimit::max(MAX_BATCH_BYTES))
}

/// The authenticated owner row is held for the entire exchange. No process can
/// return a cursor higher than an earlier write that has yet to commit.
///
/// # Errors
/// Rejects invalid batches, credentials and cursors. Storage failures roll back the whole batch.
async fn exchange(
    State(cloud): State<Cloud>,
    headers: HeaderMap,
    Json(mut input): Json<Exchange>,
) -> Result<Json<Delta>> {
    input.validate().map_err(|_| Error::Input)?;
    let mut connection =
        crate::app::metrics::acquire_personal_connection(&cloud.pool, "sync").await?;
    let mut tx = sqlx::Connection::begin(&mut *connection).await?;
    let owner = account::authenticate(&mut tx, &headers, &cloud).await?;
    let (head, privacy): (i64, i64) = sqlx::query_as(
        "SELECT cursor,privacy_cursor FROM personal.accounts WHERE id=$1 FOR UPDATE",
    )
    .bind(owner)
    .fetch_one(&mut *tx)
    .await?;
    if input.cursor > head {
        return Err(Error::Cursor);
    }
    let mut batch = records::Batch {
        owner,
        head,
        privacy,
    };
    input
        .changes
        .sort_by_key(|item| !item.document.fact.deleted());
    let mut accepted = Vec::new();
    let mut conflicts = Vec::new();
    let mut remaining = MAX_BATCH_BYTES;
    for change in input.changes {
        let id = change.document.id;
        let version = change.document.version;
        if let Some(conflict) = batch.apply(&mut tx, change).await? {
            remaining = remaining.saturating_sub(records::encode(&conflict)?.len());
            conflicts.push(conflict);
            if remaining == 0 {
                break;
            }
        } else {
            accepted.push(Acknowledgment { id, version });
        }
    }
    sqlx::query("UPDATE personal.accounts SET cursor=$2,privacy_cursor=$3 WHERE id=$1")
        .bind(owner)
        .bind(batch.head)
        .bind(batch.privacy)
        .execute(&mut *tx)
        .await?;
    // A returned page is not an acknowledgment. A device may have crashed
    // before it could persist the page to its local transaction.
    sqlx::query(
        "INSERT INTO personal.devices(account,id,acknowledged) VALUES ($1,$2,$3)
         ON CONFLICT(account,id) DO UPDATE SET
             acknowledged=greatest(personal.devices.acknowledged,$3),seen_at=now()",
    )
    .bind(owner)
    .bind(input.device)
    .bind(input.cursor)
    .execute(&mut *tx)
    .await?;
    let (devices, pending): (i64, i64) = sqlx::query_as(
        "SELECT count(*),count(*) FILTER (WHERE id<>$2 AND acknowledged<$3)
         FROM personal.devices WHERE account=$1",
    )
    .bind(owner)
    .bind(input.device)
    .bind(batch.privacy)
    .fetch_one(&mut *tx)
    .await?;
    let (changes, cursor) = page(&mut tx, &batch, input.cursor, input.include_originals).await?;
    tx.commit().await?;
    Ok(Json(Delta {
        more: cursor < batch.head,
        cursor,
        changes,
        accepted,
        conflicts,
        devices: devices as u32,
        pending_devices: pending as u32,
    }))
}

/// Filtering only skips live original bodies. Tombstones must arrive at every
/// device. A later opt-in replays from zero to fill previously withheld pages.
///
/// # Errors
/// Fails closed on query or decoding errors so the cursor cannot pass damaged records.
async fn page(
    db: &mut PgConnection,
    batch: &records::Batch,
    after: i64,
    originals: bool,
) -> Result<(Vec<Document>, i64)> {
    let rows: Vec<(i64, Vec<u8>)> = sqlx::query_as(
        "SELECT seq,body FROM personal.records
         WHERE account=$1 AND seq>$2 AND ($3 OR erased OR kind<>'original')
         ORDER BY seq LIMIT $4",
    )
    .bind(batch.owner)
    .bind(after)
    .bind(originals)
    .bind(PAGE_SIZE as i64 + 1)
    .fetch_all(db)
    .await?;
    let mut remaining = MAX_BATCH_BYTES;
    let mut cursor = after;
    let mut changes = Vec::new();
    for (seq, body) in rows {
        if changes.len() >= PAGE_SIZE || body.len() > remaining {
            return Ok((changes, cursor));
        }
        remaining -= body.len();
        changes.push(records::decode(&body)?);
        cursor = seq;
    }
    Ok((changes, batch.head))
}
