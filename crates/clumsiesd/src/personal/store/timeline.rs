//! Lookup keys for interpretations across revisions. These rows contain no
//! user text and confer no authority. Compare the actual revisions before
//! closing a period. A correction can change all keys except the document id.
use super::{Connection, Fields, Result, Statements, key, optional};
use clumsies_memory::{
    Id, formation,
    knowledge::Meaning,
    record::{Document, Fact, Kind},
    stable_id,
    world::ProjectScope,
};
use std::collections::BTreeSet;

pub(super) fn install(tx: &mut Connection) -> Result<()> {
    tx.exec(
        "CREATE TABLE interpretations (
           source_id TEXT NOT NULL, revision_id TEXT NOT NULL, semantic_id TEXT NOT NULL,
           predicate TEXT NOT NULL, alternative TEXT, PRIMARY KEY (source_id,revision_id))",
        &[],
    )?;
    tx.exec(
        "CREATE INDEX by_interpretation ON interpretations(semantic_id)",
        &[],
    )?;
    tx.exec(
        "CREATE INDEX by_relation ON interpretations(predicate,source_id)",
        &[],
    )?;
    tx.exec(
        "CREATE INDEX by_alternative ON interpretations(alternative)",
        &[],
    )?;
    tx.exec(
        "CREATE TABLE former_participants (
        source_id TEXT NOT NULL, entity_id TEXT NOT NULL,
        PRIMARY KEY (source_id,entity_id))",
        &[],
    )?;
    tx.exec(
        "CREATE INDEX by_former_participant ON former_participants(entity_id)",
        &[],
    )
}

fn alternative(m: &Meaning) -> Option<Id> {
    let claim = m.claim.as_deref()?;
    if m.only_here || matches!(claim.application, ProjectScope::Unresolved { .. }) {
        return None;
    }
    let choice = formation::choice(m)?;
    Some(stable_id(
        "alternatives",
        &[&claim.application.key(), &choice.slot.to_string()],
    ))
}

pub(super) fn replace(tx: &mut Connection, doc: &Document) -> Result<()> {
    if doc.fact.kind() != Kind::Knowledge {
        return Ok(());
    }
    tx.exec(
        "DELETE FROM interpretations WHERE source_id=$1",
        &[key(doc.id)],
    )?;
    tx.exec(
        "DELETE FROM former_participants WHERE source_id=$1",
        &[key(doc.id)],
    )?;
    let Fact::Knowledge(k) = &doc.fact else {
        return Ok(());
    };
    let mut entities = BTreeSet::new();
    for r in k.history().iter().chain([k.current()]) {
        let Some(claim) = &r.meaning.claim else {
            continue;
        };
        tx.exec(
            "INSERT INTO interpretations(source_id,revision_id,semantic_id,alternative,predicate)
            VALUES($1,$2,$3,$4,$5)",
            &[
                key(doc.id),
                key(r.id),
                key(r.meaning.key()),
                optional(alternative(&r.meaning)),
                super::string(&claim.predicate),
            ],
        )?;
        if r.id != k.current().id {
            entities.extend(claim.entities().map(|(_, e)| e.id()));
        }
    }
    for id in entities {
        tx.exec(
            "INSERT INTO former_participants(source_id,entity_id) VALUES($1,$2)",
            &[key(doc.id), key(id)],
        )?;
    }
    Ok(())
}

/// Semantic equality and a known exclusive alternative are independent
/// of the document's original id and of the recall window for a project.
pub(in crate::personal) fn related(tx: &mut Connection, m: &Meaning) -> Result<Vec<Id>> {
    let mut ids = BTreeSet::new();
    for row in tx.rows(
        "SELECT DISTINCT source_id FROM interpretations WHERE semantic_id=$1",
        &[key(m.key())],
    )? {
        ids.insert(row.id("source_id")?);
    }
    if let Some(slot) = alternative(m) {
        for row in tx.rows(
            "SELECT DISTINCT source_id FROM interpretations WHERE alternative=$1",
            &[key(slot)],
        )? {
            ids.insert(row.id("source_id")?);
        }
    }
    Ok(ids.into_iter().collect())
}

pub(in crate::personal) fn was_participant(
    tx: &mut Connection,
    source: Id,
    entity: Id,
) -> Result<bool> {
    Ok(tx
        .one(
            "SELECT entity_id FROM former_participants WHERE source_id=$1 AND entity_id=$2",
            &[key(source), key(entity)],
        )?
        .is_some())
}

pub(in crate::personal) fn former(tx: &mut Connection, entity: Id) -> Result<Vec<Id>> {
    tx.rows(
        "SELECT source_id FROM former_participants WHERE entity_id=$1 LIMIT 64",
        &[key(entity)],
    )?
    .iter()
    .map(|row| row.id("source_id"))
    .collect()
}

/// Search by relation before the bounded general-purpose recency window.
/// Historical predicate rows are only hints; the caller verifies the selected
/// version and effective interval. None is reserved for an explicit request
/// for facts across projects.
pub(in crate::personal) fn by_predicate(
    tx: &mut Connection,
    entity: Option<Id>,
    predicates: &[&str],
    history: bool,
) -> Result<Vec<Id>> {
    if predicates.is_empty() {
        return Ok(Vec::new());
    }
    let mut values = predicates
        .iter()
        .map(|v| super::string(v))
        .collect::<Vec<_>>();
    let params = (1..=values.len())
        .map(|i| format!("${i}"))
        .collect::<Vec<_>>()
        .join(",");
    let mut sql = String::from(
        "SELECT DISTINCT i.source_id,r.seq FROM interpretations i
        JOIN records r ON r.id=i.source_id ",
    );
    if let Some(id) = entity {
        values.push(key(id));
        sql.push_str(&format!(
            "JOIN entity_names n ON n.source_id=i.source_id AND n.entity_id=${} ",
            values.len()
        ));
    }
    sql.push_str(&format!(
        "WHERE r.deleted=false AND r.descriptive=true AND i.predicate IN ({params})"
    ));
    if !history {
        sql.push_str(" AND r.status='active'");
    }
    sql.push_str(" ORDER BY r.seq DESC LIMIT 24");
    tx.rows(&sql, &values)?
        .iter()
        .map(|row| row.id("source_id"))
        .collect()
}
