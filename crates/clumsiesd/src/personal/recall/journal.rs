//! A host can report adoption only for the exact versions offered to that
//! session. Receipts contain references, never the original prompt.
use super::{
    Error, Result,
    store::{self, Connection, Fields, Statements, Store, key, optional},
};
use clumsies_memory::{
    Id, RuleError,
    feedback::Response,
    recall::{Outcome, Record, Reference, StopReason},
    stable_id,
};
use hawdb::Value;
use store::offers::{JournalEntry, OfferProof};

pub(super) fn load(conn: &mut Connection, id: Id) -> Result<Option<Record>> {
    conn.one("SELECT content FROM recalls WHERE id=$1", &[key(id)])?
        .map(|r| Ok(serde_json::from_slice(r.bytes("content")?)?))
        .transpose()
}

impl Store {
    pub async fn adopt(
        &self,
        host: String,
        session: String,
        id: Id,
        used: Vec<Reference>,
    ) -> Result<Record> {
        self.write(move |tx| {
            let prefs = store::settings(tx)?.values;
            if !prefs.observe || !prefs.allows(&host) {
                return Err(Error::Denied);
            }
            let row = tx
                .one("SELECT content FROM recalls WHERE id=$1", &[key(id)])?
                .ok_or(Error::Missing)?;
            let mut entry: JournalEntry = serde_json::from_slice(row.bytes("content")?)?;
            let record = &mut entry.record;
            if record.session != stable_id("session", &[&host, &session]) {
                return Err(Error::Denied);
            }
            if used.len() > record.offered.len() {
                return Err(RuleError::Invalid("adoption count").into());
            }
            record.report_use(&used)?;
            tx.exec(
                "UPDATE recalls SET content=$1 WHERE id=$2",
                &[Value::Binary(serde_json::to_vec(&entry)?), key(id)],
            )?;
            tx.exec(
                "UPDATE library SET generation=generation+1 WHERE singleton=1",
                &[],
            )?;
            Ok(entry.record)
        })
        .await
    }
}

pub(super) async fn finish(
    db: &Store,
    settings_id: Id,
    hash: Vec<u8>,
    outcome: Outcome,
) -> Result<Outcome> {
    let device = db.device;
    db.write(move |tx| save(tx, device, settings_id, hash, outcome))
        .await
}

fn save(
    tx: &mut Connection,
    device: Id,
    settings_id: Id,
    hash: Vec<u8>,
    mut outcome: Outcome,
) -> Result<Outcome> {
    let settings = store::settings(tx)?;
    if settings.version != settings_id {
        return Err(RuleError::StaleRevision.into());
    }
    if let Some(id) = outcome.record.experience
        && tx
            .one(
                "SELECT id FROM records WHERE id=$1 AND deleted=false",
                &[key(id)],
            )?
            .is_none()
    {
        return Err(RuleError::SourceUnavailable.into());
    }
    let mut checked = Vec::new();
    for hit in outcome.hits {
        let r = &hit.reference;
        let valid = tx
            .one(
                "SELECT id FROM records WHERE id=$1 AND version=$2 AND deleted=false",
                &[key(r.id), key(r.revision)],
            )?
            .is_some();
        let path_valid = if let Some(via) = hit.via {
            tx.one(
                "SELECT id FROM records WHERE id=$1 AND version=$2 AND deleted=false",
                &[key(via.id), key(via.revision)],
            )?
            .is_some()
        } else {
            true
        };
        if valid && path_valid {
            checked.push(hit);
        } else {
            outcome
                .missing
                .push("一条记忆刚刚发生了更改，未提供旧内容。".to_owned());
        }
    }
    outcome.hits = checked;
    let record = &mut outcome.record;
    record.offered = outcome.hits.iter().map(|v| v.reference).collect();
    if record.offered.is_empty() && record.reason == StopReason::Sufficient {
        record.reason = StopReason::Unavailable;
    }
    // With observation paused, return the answer in memory only. Do not
    // retain the query fingerprint, session, attributed feedback or offers.
    if !settings.values.observe {
        return Ok(outcome);
    }
    if record.elapsed_us <= u64::from(record.allowance.budget_ms) * 1000 {
        for reference in &record.offered {
            super::capacity::found(
                tx,
                device,
                *reference,
                record.allowance.budget_ms,
                record.at,
            )?;
        }
    }
    if record.response == Response::Expand
        && tx
            .one(
                "SELECT id FROM recalls WHERE action_id=$1 AND expanded=true LIMIT 1",
                &[optional(record.action)],
            )?
            .is_some()
    {
        return Err(RuleError::StaleRevision.into());
    }
    if load(tx, record.id)?.is_some() {
        return Err(RuleError::StaleRevision.into());
    }
    tx.exec(
        "INSERT INTO recalls(id,session_key,experience,action_id,feedback,expanded,
                             recorded_at,fingerprint,content)
         VALUES($1,$2,$3,$4,$5,$6,$7,$8,$9)",
        &[
            key(record.id),
            key(record.session),
            optional(record.experience),
            optional(record.action),
            optional(record.feedback),
            Value::Bool(record.response == Response::Expand),
            Value::Int(record.at),
            Value::Binary(hash),
            Value::Binary(serde_json::to_vec(&JournalEntry {
                record: record.clone(),
                proofs: outcome.hits.iter().map(OfferProof::new).collect(),
            })?),
        ],
    )?;
    store::offers::project(tx, record)?;
    tx.exec(
        "UPDATE library SET generation=generation+1 WHERE singleton=1",
        &[],
    )?;
    Ok(outcome)
}
