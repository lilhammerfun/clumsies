//! Personal commands check the opaque **document** version. Evidence can
//! change even when the wording and semantic revision of a memory are stable.
use super::store::{Fields, Statements, key};
use super::{
    Result, learning, now,
    store::{self, Connection, Store},
};
use clumsies_memory::{
    Id, RuleError, Timestamp,
    experience::{Coverage, original_id},
    knowledge::Change,
    record::{Document, Fact, Kind},
};

impl Store {
    pub async fn change(&self, id: Id, version: Id, mut op: Change) -> Result<Id> {
        self.write(move |tx| {
            let current = revision(tx, id, version)?;
            let at = now();
            let fact = match current.fact {
                Fact::Knowledge(mut k) => {
                    if let Change::Correct { meaning } = &mut op {
                        learning::constrain(tx, meaning, &k.current().meaning)?;
                    }
                    k.change(k.current().id, op, at)?;
                    Fact::Knowledge(k)
                }
                Fact::Experience(mut e) => {
                    let Change::Protect { enabled } = op else {
                        return Err(RuleError::InvalidTransition.into());
                    };
                    e.protected = enabled;
                    Fact::Experience(e)
                }
                _ => return Err(RuleError::InvalidTransition.into()),
            };
            let updated = Document::new(id, fact, at);
            store::put(tx, &updated)?;

            Ok(updated.version)
        })
        .await
    }

    pub async fn delete(&self, id: Id, version: Id) -> Result<()> {
        self.write(move |tx| {
            let doc = revision(tx, id, version)?;
            if !matches!(doc.fact, Fact::Experience(_) | Fact::Knowledge(_)) {
                return Err(RuleError::InvalidTransition.into());
            }
            forget(tx, &doc, now())?;

            Ok(())
        })
        .await
    }

    pub async fn release_originals(&self, id: Id, version: Id) -> Result<usize> {
        self.write(move |tx| {
            let doc = revision(tx, id, version)?;
            let Fact::Experience(e) = &doc.fact else {
                return Err(RuleError::InvalidTransition.into());
            };
            if e.protected {
                return Err(RuleError::InvalidTransition.into());
            }
            let events = tx.rows(
                "SELECT * FROM records WHERE parent=$1 AND kind='observation' AND deleted=false",
                &[key(id)],
            )?;
            let mut changed = 0;
            let at = now();
            for row in events {
                let event = store::decode(&row)?;
                if release(tx, &event, at)? {
                    changed += 1;
                }
            }
            if changed > 0 {
                store::put(tx, &Document::new(id, doc.fact, at))?;
            }

            Ok(changed)
        })
        .await
    }
}

pub(super) fn revision(conn: &mut Connection, id: Id, expected: Id) -> Result<Document> {
    let doc = store::get(conn, id)?;
    if expected != doc.version {
        return Err(RuleError::StaleRevision.into());
    }
    Ok(doc)
}

pub(super) fn forget(conn: &mut Connection, doc: &Document, at: Timestamp) -> Result<()> {
    if matches!(doc.fact, Fact::Experience(_)) {
        remove_dependents(conn, doc.id, at)?;
    }
    store::put(conn, &doc.tombstone(at))
}

/// Do not need to decode large (or damaged) originals to forget them.
/// Work in batches while holding the same write transaction.
pub(super) fn remove_dependents(conn: &mut Connection, id: Id, at: Timestamp) -> Result<()> {
    loop {
        let rows = conn.rows(
            "SELECT id,kind FROM records WHERE parent=$1 AND deleted=false LIMIT 128",
            &[key(id)],
        )?;
        if rows.is_empty() {
            break;
        }
        for row in rows {
            let child = row.id("id")?;
            let removed = match row.text("kind")? {
                "original" => Kind::Original,
                "observation" => Kind::Observation,
                "episode" => Kind::Episode,
                _ => return Err(super::Error::Integrity),
            };
            let tombstone = Fact::Tombstone {
                removed,
                parent: Some(id),
            };
            store::put(conn, &Document::new(child, tombstone, at))?;
        }
    }
    let refs = store::incoming(conn, id, &["in_experience", "previous_experience"])?;
    for child in refs {
        let doc = store::get(conn, child)?;
        if let Some(mut updated) = doc.forget_experience(id, at) {
            if let Fact::Knowledge(k) = &mut updated.fact {
                store::attention::rebuild_retention(conn, k)?;
            }
            store::put(conn, &updated)?;
        }
    }
    conn.exec("DELETE FROM offers WHERE experience=$1", &[key(id)])?;
    conn.exec("DELETE FROM recalls WHERE experience=$1", &[key(id)])?;
    Ok(())
}

pub(super) fn release(conn: &mut Connection, doc: &Document, at: Timestamp) -> Result<bool> {
    let Fact::Observation(mut o) = doc.fact.clone() else {
        return Err(RuleError::InvalidTarget.into());
    };
    if !matches!(o.coverage, Coverage::Full | Coverage::Partial) {
        return Ok(false);
    }
    o.coverage = Coverage::Discarded;
    let removed = Fact::Tombstone {
        removed: Kind::Original,
        parent: Some(o.experience),
    };
    store::put(conn, &Document::new(original_id(doc.id), removed, at))?;
    store::put(conn, &Document::new(doc.id, Fact::Observation(o), at))?;
    conn.exec(
        "DELETE FROM analysis_queue WHERE event_id=$1",
        &[key(doc.id)],
    )?;
    Ok(true)
}
