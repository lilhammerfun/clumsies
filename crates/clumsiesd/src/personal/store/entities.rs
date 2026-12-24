//! A shared entity can occur in many statements. Its name index and native
//! graph links are projections of live documents, rebuilt on local and
//! remote writes in the same transaction. Removing the last owner erases it.
use super::{Connection, Fields, Result, Statements, graph, key, optional, string};
use clumsies_memory::{
    Id,
    knowledge::Validity,
    record::{Document, Fact, Kind},
    world::{Entity, name_key},
};
use std::collections::{BTreeMap, BTreeSet};

pub(super) fn install(tx: &mut Connection) -> Result<()> {
    tx.exec(
        "CREATE TABLE entity_names (
        source_id TEXT NOT NULL, entity_id TEXT NOT NULL, role TEXT NOT NULL,
        alias_name TEXT NOT NULL, prefix TEXT NOT NULL, entity_kind TEXT NOT NULL,
        display_name TEXT NOT NULL, discriminator TEXT, searchable BOOLEAN NOT NULL,
        PRIMARY KEY (source_id,entity_id,role,alias_name))",
        &[],
    )?;
    tx.exec(
        "CREATE INDEX by_entity ON entity_names(entity_id,role)",
        &[],
    )?;
    tx.exec(
        "CREATE INDEX by_name_prefix ON entity_names(prefix,searchable)",
        &[],
    )?;
    tx.exec(
        "CREATE INDEX by_entity_name ON entity_names(alias_name,entity_kind)",
        &[],
    )
}

pub(super) fn replace(tx: &mut Connection, doc: &Document) -> Result<()> {
    if !matches!(doc.fact.kind(), Kind::Knowledge | Kind::Observation) {
        return Ok(());
    }
    let mut previous = BTreeSet::new();
    for row in tx.rows(
        "SELECT entity_id FROM entity_names WHERE source_id=$1",
        &[key(doc.id)],
    )? {
        previous.insert(row.id("entity_id")?);
    }
    if !previous.is_empty() {
        tx.exec(
            "DELETE FROM entity_names WHERE source_id=$1",
            &[key(doc.id)],
        )?;
    }
    let mut bindings = Vec::new();
    let mut searchable = true;
    let mut reassigned = &[][..];
    match &doc.fact {
        Fact::Observation(o) => {
            if let Some(place) = &o.observed_in {
                bindings.push(("observed_in", place));
            }
            bindings.extend(o.mentions.iter().map(|e| ("mentions", e)));
        }
        Fact::Knowledge(k) => {
            let r = k.current();
            reassigned = &r.bindings;
            searchable = r.validity == Validity::Active;
            if let Some(claim) = &r.meaning.claim {
                bindings.extend(claim.entities());
            }
            // Explicitly clear a previous predicate when the owner corrected it.
            let predicate = r
                .meaning
                .claim
                .as_ref()
                .map_or("", |c| c.predicate.as_str());
            tx.query_with_params("MATCH (n:Memory {id: $id}) SET n.predicate = $predicate, n.valid_at = $start, n.recorded_at = $recorded, n.state = $state RETURN n.id AS id",
              &BTreeMap::from([
                ("id".into(),key(doc.id)),("predicate".into(),string(predicate)),
                ("start".into(),hawdb::Value::Int(r.time().valid_at)),
                ("recorded".into(),hawdb::Value::Int(r.time().recorded_at)),
                ("state".into(),string(&format!("{:?}",r.validity))),
              ]))?;
        }
        _ => {}
    }
    let mut inserted = BTreeSet::new();
    for (role, entity) in bindings {
        let id = entity.id();
        if !inserted.insert((role, id)) {
            continue;
        }
        previous.remove(&id);
        graph::ensure(tx, id)?;
        tx.query_with_params(
            "MATCH (s:Memory {id: $source}), (e:Memory {id: $entity})
            SET e.title = $name, e.category = 'entity', e.entity_kind = $kind
            RETURN e.id AS id",
            &BTreeMap::from([
                ("source".into(), key(doc.id)),
                ("entity".into(), key(id)),
                ("name".into(), string(&entity.name)),
                ("kind".into(), string(&entity.kind)),
            ]),
        )?;
        // Prefix open-vocabulary roles to keep them separate from owned
        // revision and feedback nodes (which have cascading deletion).
        tx.query_with_params(
            "MATCH (s:Memory {id: $source}), (e:Memory {id: $entity})
            CREATE (s)-[:LINK {relation: $role}]->(e)",
            &BTreeMap::from([
                ("source".into(), key(doc.id)),
                ("entity".into(), key(id)),
                ("role".into(), string(&format!("entity:{role}"))),
            ]),
        )?;
        let previous_names = reassigned
            .iter()
            .filter(|b| b.to == id)
            .flat_map(|b| b.former_names.iter().map(String::as_str));
        for name in entity
            .names()
            .chain(previous_names)
            .map(name_key)
            .collect::<BTreeSet<_>>()
        {
            let prefix = name.chars().take(2).collect::<String>();
            tx.exec("INSERT INTO entity_names(source_id,entity_id,role,alias_name,prefix,
                entity_kind,display_name,discriminator,searchable) VALUES($1,$2,$3,$4,$5,$6,$7,$8,$9)",
                &[key(doc.id),key(id),string(role),string(&name),string(&prefix),string(&entity.kind),
                  string(&entity.name),optional(entity.identity),hawdb::Value::Bool(searchable)])?;
        }
    }
    for id in previous {
        if tx
            .one(
                "SELECT entity_id FROM entity_names WHERE entity_id=$1 LIMIT 1",
                &[key(id)],
            )?
            .is_none()
        {
            graph::erase(tx, id)?;
        }
    }
    Ok(())
}

/// Read only names which might occur in the text. Never load source documents
/// to build a matcher. An oversized set is ambiguous, never an arbitrary winner.
pub(in crate::personal) fn names(
    tx: &mut Connection,
    text: &str,
    writing: bool,
) -> Result<Option<Vec<(String, Entity)>>> {
    let normalized = name_key(text);
    let mut chars = normalized.chars().peekable();
    let mut prefixes = BTreeSet::new();
    while let Some(c) = chars.next() {
        if c.is_whitespace() {
            continue;
        }
        let mut pair = c.to_string();
        if let Some(next) = chars.peek() {
            pair.push(*next);
        }
        prefixes.insert(pair);
        if !c.is_ascii() || !chars.peek().is_some_and(|n| n.is_ascii_alphanumeric()) {
            prefixes.insert(c.to_string());
        }
        if prefixes.len() > 2048 {
            // Never interpret a truncated lookup as evidence of a new name.
            return Ok(None);
        }
    }
    if prefixes.is_empty() {
        return Ok(Some(Vec::new()));
    }
    let visibility = if writing { "" } else { "searchable=true AND " };
    let values = prefixes.iter().map(|v| string(v)).collect::<Vec<_>>();
    let mut rows = Vec::new();
    for batch in values.chunks(256) {
        let placeholders = (1..=batch.len())
            .map(|i| format!("${i}"))
            .collect::<Vec<_>>()
            .join(",");
        let sql = format!(
            "SELECT DISTINCT alias_name,entity_id,entity_kind,display_name,discriminator,searchable
            FROM entity_names WHERE {visibility}role<>'mentions'
            AND entity_kind<>'alias' AND prefix IN ({placeholders}) LIMIT 513"
        );
        rows.extend(tx.rows(&sql, batch)?);
        if rows.len() > 512 {
            return Ok(None);
        }
    }
    let mut names = Vec::new();
    let mut inactive = Vec::new();
    for row in rows {
        let mut entity = Entity::named(row.text("entity_kind")?, row.text("display_name")?);
        entity.identity = row.optional_id("discriminator")?;
        restore_id(&mut entity, row.id("entity_id")?)?;
        let label = row.text("alias_name")?;
        if row.flag("searchable")? {
            names.push((label.to_owned(), entity));
        } else if label == name_key(&entity.name) {
            // Reuse the primary id for a repeated candidate or a withdrawn
            // statement. Its aliases and authority stay inactive.
            inactive.push((label.to_owned(), entity));
        }
    }
    inactive.retain(|(label, _)| !names.iter().any(|(s, _)| s == label));
    names.extend(inactive);
    Ok(Some(names))
}

// v5+ projections already store the actual graph id. An existing library
// can supply it without migrating, rewriting or resynchronizing any records.
fn restore_id(entity: &mut Entity, id: Id) -> Result<()> {
    if entity.id() != id {
        entity.anchor = Some(id);
        entity.validate()?;
    }
    Ok(())
}

/// Resolve only through a recorded subject/object edge. A shared session,
/// checkout, or mere co-occurrence of two names is insufficient.
pub(in crate::personal) fn neighbours(tx: &mut Connection, id: Id) -> Result<BTreeSet<Id>> {
    let rows = tx.rows(
        "SELECT DISTINCT b.entity_id FROM entity_names a JOIN entity_names b
         ON a.source_id=b.source_id WHERE a.entity_id=$1 AND a.searchable=true
         AND ((a.role='subject' AND b.role='object') OR
              (a.role='object' AND b.role='subject')) LIMIT 129",
        &[key(id)],
    )?;
    if rows.len() > 128 {
        return Ok(BTreeSet::new());
    }
    rows.iter().map(|row| row.id("entity_id")).collect()
}

/// The checkout alone makes a project relevant, not every fact about it.
/// Alongside the predicate index, keep scoped rules and any descriptions
/// with relevant text (e.g. "cache" in a question about storage).
/// Only the verifier may turn an id into content for the caller.
pub(in crate::personal) fn contextual(
    tx: &mut Connection,
    project: Id,
    terms: &BTreeSet<String>,
    limit: usize,
) -> Result<Vec<Id>> {
    use clumsies_memory::text;
    let mut ids = Vec::new();
    for row in tx.rows(
        "SELECT id,descriptive,searchable FROM records
         WHERE deleted=false AND kind='knowledge' AND status='active'
         AND id IN (SELECT source_id FROM entity_names WHERE entity_id=$1)
         ORDER BY descriptive ASC, seq DESC LIMIT $2",
        &[key(project), hawdb::Value::Int(limit.min(64) as i64)],
    )? {
        if row.flag("descriptive")? {
            let value = text::normalized(row.text("searchable")?);
            if !terms.iter().any(|term| value.contains(term)) {
                continue;
            }
        }
        ids.push(row.id("id")?);
    }
    Ok(ids)
}

/// Fetch an entity's statements before the general recent-instruction window.
/// The calling verifier checks the current document and its evidence.
pub(in crate::personal) fn statements(
    tx: &mut Connection,
    entity: Id,
    history: bool,
) -> Result<Vec<Id>> {
    let sql = if history {
        "SELECT DISTINCT n.source_id,r.seq,r.descriptive FROM entity_names n JOIN records r ON r.id=n.source_id
         WHERE n.entity_id=$1 AND r.kind='knowledge' AND r.deleted=false ORDER BY r.descriptive ASC, r.seq DESC LIMIT 64"
    } else {
        "SELECT DISTINCT n.source_id,r.seq,r.descriptive FROM entity_names n JOIN records r ON r.id=n.source_id
         WHERE n.entity_id=$1 AND r.kind='knowledge' AND r.deleted=false AND r.status='active'
         ORDER BY r.descriptive ASC, r.seq DESC LIMIT 64"
    };
    tx.rows(sql, &[key(entity)])?
        .iter()
        .map(|row| row.id("source_id"))
        .collect()
}

/// The owner can select a known checkout even if multiple repositories
/// have the same name. Only names and opaque identities leave this view.
pub(in crate::personal) fn projects(tx: &mut Connection) -> Result<Vec<Entity>> {
    let mut result = Vec::new();
    for row in tx.rows(
        "SELECT DISTINCT entity_id,display_name, discriminator FROM entity_names
        WHERE searchable=true AND role<>'mentions' AND entity_kind='project' ORDER BY display_name LIMIT 128",
        &[],
    )? {
        let mut project = Entity::project(row.text("display_name")?);
        project.identity = row.optional_id("discriminator")?;
        restore_id(&mut project, row.id("entity_id")?)?;
        result.push(project);
    }
    Ok(result)
}
