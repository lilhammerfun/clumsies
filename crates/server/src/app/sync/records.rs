//! Content replacement and evidence invalidation inside an owner transaction.

use super::{Document, Error, Id, Result};
use clumsies_memory::{
    record::Kind,
    sync::{MAX_DOCUMENT_BYTES, Mutation},
};
use sqlx::PgConnection;

/// Serialize once into an opaque byte column so any valid UTF-8 input,
/// including escaped NUL in tool output, round-trips exactly.
///
/// # Errors
/// Rejects oversized or unserializable records.
pub(super) fn encode(doc: &Document) -> Result<Vec<u8>> {
    let bytes = serde_json::to_vec(doc).map_err(|_| Error::Unavailable)?;
    if bytes.len() > MAX_DOCUMENT_BYTES {
        return Err(Error::Input);
    }
    Ok(bytes)
}

/// Decode a stored aggregate without reusing malformed rows.
///
/// # Errors
/// Returns Unavailable when the persisted bytes cannot be decoded.
pub(super) fn decode(bytes: &[u8]) -> Result<Document> {
    serde_json::from_slice(bytes).map_err(|_| Error::Unavailable)
}

/// One serial sequence per library; no global sequence exposes another
/// person's activity.
pub(super) struct Batch {
    /// Verified identity.
    pub owner: Id,
    /// Cursor including uncommitted changes in this transaction.
    pub head: i64,
    /// Most recent revocation or deletion awaiting other devices.
    pub privacy: i64,
}

impl Batch {
    /// Return the authoritative version on conflict. Tombstones are terminal
    /// even when the uploader was offline for the entire previous exchange.
    ///
    /// # Errors
    /// Rejects a changed record identity or a failed write. Normal version conflicts return data.
    pub(super) async fn apply(
        &mut self,
        conn: &mut PgConnection,
        item: Mutation,
    ) -> Result<Option<Document>> {
        let Mutation {
            document: mut incoming,
            base,
        } = item;
        let prior: Option<Vec<u8>> =
            sqlx::query_scalar("SELECT body FROM personal.records WHERE account=$1 AND id=$2")
                .bind(self.owner)
                .bind(incoming.id)
                .fetch_optional(&mut *conn)
                .await?;
        if let Some(bytes) = prior {
            let current = decode(&bytes)?;
            if !current.same_object(&incoming) {
                return Err(Error::Input);
            }
            if current.version == incoming.version {
                if current != incoming {
                    return Err(Error::Input);
                }
                return Ok(None);
            }
            if current.fact.deleted() || (!incoming.fact.deleted() && base != Some(current.version))
            {
                return Ok(Some(current));
            }
        }
        let original_version = incoming.version;
        let sources = incoming.source_experiences();
        if !sources.is_empty() && !incoming.fact.deleted() {
            let erased: Vec<Id> = sqlx::query_scalar(
                "SELECT id FROM personal.records WHERE account=$1
                AND erased AND kind='experience' AND id=ANY($2)",
            )
            .bind(self.owner)
            .bind(sources)
            .fetch_all(&mut *conn)
            .await?;
            for source in erased {
                if let Some(updated) = incoming.forget_experience(source, incoming.changed_at) {
                    incoming = updated;
                }
            }
        }
        self.write(conn, &incoming).await?;
        if incoming.fact.deleted() && incoming.fact.kind() == Kind::Experience {
            self.remove_dependents(conn, &incoming).await?;
        }
        Ok((incoming.version != original_version).then_some(incoming))
    }

    /// Recompute affected facts in bounded units. Removing links and replacing
    /// a body happen in this same transaction; there is no old log to replay.
    ///
    /// # Errors
    /// Aborts if any dependent cannot be read, invalidated or replaced.
    async fn remove_dependents(
        &mut self,
        conn: &mut PgConnection,
        removed: &Document,
    ) -> Result<()> {
        loop {
            let rows: Vec<Vec<u8>> = sqlx::query_scalar(
                "SELECT body FROM personal.records WHERE account=$1 AND NOT erased AND
                (parent=$2 OR sources @> ARRAY[$2]::uuid[]) LIMIT 32",
            )
            .bind(self.owner)
            .bind(removed.id)
            .fetch_all(&mut *conn)
            .await?;
            if rows.is_empty() {
                break;
            }
            for body in rows {
                let doc = decode(&body)?
                    .forget_experience(removed.id, removed.changed_at)
                    .ok_or(Error::Unavailable)?;
                self.write(conn, &doc).await?;
            }
        }
        Ok(())
    }

    /// Persist one final version, updating its position in the pull stream.
    ///
    /// # Errors
    /// Aborts on sequence exhaustion, encoding failure or database error.
    async fn write(&mut self, conn: &mut PgConnection, doc: &Document) -> Result<()> {
        self.head = self.head.checked_add(1).ok_or(Error::Unavailable)?;
        if doc.fact.deleted() || doc.fact.revoked() {
            self.privacy = self.head;
        }
        sqlx::query(
            "INSERT INTO personal.records(account,id,version,seq,kind,parent,erased,sources,body)
            VALUES($1,$2,$3,$4,$5,$6,$7,$8,$9)
            ON CONFLICT(account,id) DO UPDATE SET version=excluded.version,seq=excluded.seq,
            erased=excluded.erased,sources=excluded.sources,body=excluded.body",
        )
        .bind(self.owner)
        .bind(doc.id)
        .bind(doc.version)
        .bind(self.head)
        .bind(doc.fact.kind().as_str())
        .bind(doc.fact.parent())
        .bind(doc.fact.deleted())
        .bind(doc.source_experiences())
        .bind(encode(doc)?)
        .execute(conn)
        .await?;
        Ok(())
    }
}
