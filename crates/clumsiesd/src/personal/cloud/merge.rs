//! Never let a network response replace changes made while it was in flight.
use crate::personal::{
    Error, Result, changes, now,
    store::{self, Connection, Fields, Statements, key},
};
use clumsies_memory::{
    Id,
    record::{Document, Fact, Kind},
    sync::{Delta, Exchange, PAGE_SIZE},
};
use hawdb::Value;
use std::collections::HashSet;

pub(super) fn apply(tx: &mut Connection, page: &Exchange, delta: &Delta) -> Result<()> {
    if delta.accepted.len() + delta.conflicts.len() > page.changes.len()
        || delta.changes.len() > PAGE_SIZE
    {
        return Err(Error::Integrity);
    }
    let mut answered = HashSet::new();
    for ack in &delta.accepted {
        if !answered.insert(ack.id)
            || !page
                .changes
                .iter()
                .any(|c| c.document.id == ack.id && c.document.version == ack.version)
        {
            return Err(Error::Integrity);
        }
        let current = tx
            .one("SELECT version FROM records WHERE id=$1", &[key(ack.id)])?
            .ok_or(Error::Integrity)?;
        acknowledge(tx, ack.id, current.id("version")?, ack.version)?;
    }
    for doc in &delta.conflicts {
        if !answered.insert(doc.id) || !page.changes.iter().any(|c| c.document.same_object(doc)) {
            return Err(Error::Integrity);
        }
    }
    // Invalidate old parents first, even when a dependant was also in the
    // request or the server had not yet heard about that local child.
    let mut docs: Vec<_> = delta.changes.iter().chain(&delta.conflicts).collect();
    docs.sort_by_key(|doc| !(doc.fact.deleted() && doc.fact.kind() == Kind::Experience));
    for doc in docs {
        doc.validate()?;
        if !page.include_originals && matches!(doc.fact, Fact::Original(_)) {
            return Err(Error::Integrity);
        }
        receive(tx, doc)?;
    }
    Ok(())
}

fn acknowledge(tx: &mut Connection, id: Id, local: Id, base: Id) -> Result<()> {
    tx.exec(
        "UPDATE records SET base=$2,dirty=$3 WHERE id=$1",
        &[key(id), key(base), Value::Bool(local != base)],
    )
}

fn receive(tx: &mut Connection, remote: &Document) -> Result<()> {
    let row = tx.one(
        "SELECT id,version,base,dirty,content,compressed,digest FROM records WHERE id=$1",
        &[key(remote.id)],
    )?;
    let mut doc = remote.clone();
    if let Some(local) = &row {
        let version = local.id("version")?;
        let base = local.optional_id("base")?;
        if base == Some(remote.version) {
            return Ok(());
        }
        if version == remote.version {
            return acknowledge(tx, remote.id, version, version);
        }
        let previous = store::decode(local)?;
        if !remote.same_object(&previous) {
            return Err(Error::Integrity);
        }
        if local.flag("dirty")? || previous.fact.deleted() {
            doc = remote.reconcile(&previous, now())?;
        }
    }
    if doc.fact.deleted() && doc.fact.kind() == Kind::Experience {
        changes::remove_dependents(tx, doc.id, now())?;
    }
    // A local deletion can be newer than the server snapshot. It dominates
    // remote citations that were not present at the time of the local edit.
    if !doc.fact.deleted() {
        for source in doc.source_experiences() {
            if let Some(row) = tx.one("SELECT deleted FROM records WHERE id=$1", &[key(source)])?
                && row.flag("deleted")?
                && let Some(redacted) = doc.forget_experience(source, now())
            {
                doc = redacted;
            }
        }
    }
    if doc.version != remote.version
        && let clumsies_memory::record::Fact::Knowledge(k) = &mut doc.fact
    {
        store::attention::rebuild_retention(tx, k)?;
    }
    store::write_remote(tx, &doc, remote.version)
}
