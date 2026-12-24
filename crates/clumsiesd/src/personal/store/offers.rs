//! Local reverse lookup for the exact versions offered on this device.
//! The journal is authoritative. The projection stores no prompt or answer.
use super::{Connection, Fields, Result, Statements, key, optional};
use clumsies_memory::{
    Id,
    recall::{Hit, Record, Reference},
};
use hawdb::Value;
use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};

/// Stored only in this device's existing recall journal. Flattening preserves
/// previous journal entries and the public Record contract. Do not keep a
/// second copy of prompts, quotations or deleted memories.
#[derive(Serialize, Deserialize)]
pub(in crate::personal) struct JournalEntry {
    #[serde(flatten)]
    pub record: Record,
    #[serde(default)]
    pub proofs: Vec<OfferProof>,
}

#[derive(Serialize, Deserialize)]
pub(in crate::personal) struct OfferProof {
    pub reference: Reference,
    pub meaning_version: Option<Id>,
    pub historical: bool,
    pub partial: bool,
    pub via: Option<Reference>,
    fingerprint: [u8; 32],
}

impl OfferProof {
    pub fn new(hit: &Hit) -> Self {
        Self {
            reference: hit.reference,
            meaning_version: hit.meaning_version,
            historical: hit.historical,
            partial: hit.partial,
            via: hit.via,
            fingerprint: Self::digest(hit.reference, &hit.text),
        }
    }
    fn digest(reference: Reference, text: &str) -> [u8; 32] {
        Sha256::new()
            .chain_update(reference.revision.as_bytes())
            .chain_update(text.as_bytes())
            .finalize()
            .into()
    }
    pub fn matches(&self, text: &str) -> bool {
        self.fingerprint == Self::digest(self.reference, text)
    }
}

pub(super) fn install(tx: &mut Connection) -> Result<()> {
    tx.exec(
        "CREATE TABLE offers (
        object_id TEXT NOT NULL, recall_id TEXT NOT NULL, experience TEXT,
        recorded_at BIGINT NOT NULL, PRIMARY KEY (object_id, recall_id)
    )",
        &[],
    )?;
    tx.exec(
        "CREATE INDEX offered_at ON offers(object_id,recorded_at)",
        &[],
    )?;
    tx.exec("CREATE INDEX offered_in ON offers(experience)", &[])?;
    let mut offset = 0;
    loop {
        let rows = tx.rows(
            "SELECT content FROM recalls ORDER BY recorded_at,id LIMIT 64 OFFSET $1",
            &[Value::Int(offset)],
        )?;
        for row in &rows {
            let record = serde_json::from_slice(row.bytes("content")?)?;
            project(tx, &record)?;
        }
        if rows.len() < 64 {
            return Ok(());
        }
        offset += 64;
    }
}

pub(in crate::personal) fn project(tx: &mut Connection, record: &Record) -> Result<()> {
    for reference in &record.offered {
        tx.exec(
            "INSERT INTO offers(object_id, recall_id, experience, recorded_at) VALUES($1,$2,$3,$4)",
            &[
                key(reference.id),
                key(record.id),
                optional(record.experience),
                Value::Int(record.at),
            ],
        )?;
    }
    Ok(())
}
