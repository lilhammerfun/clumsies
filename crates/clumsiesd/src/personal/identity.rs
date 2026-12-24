//! Identity edits are scoped to the open personal library. The owner and
//! explicit user clarifications share the same revision and evidence rules.
mod clarification;
mod reference;
use super::{
    Result, changes, now,
    store::{self, Connection, Fields, Statements, Store, key},
};
pub(super) use clarification::{clarify, compares_identities};
use clumsies_bridge::api::{IdentityAction, IdentityEdit, IdentityResult, StatementVersion};
use clumsies_memory::{
    Id, RuleError, Timestamp,
    knowledge::{Evidence, Validity},
    record::{Document, Fact},
    stable_id,
    world::Entity,
};
pub(super) use reference::resolve_reference;
use std::collections::BTreeSet;

impl Store {
    pub async fn resolve_identity(&self, edit: IdentityEdit) -> Result<IdentityResult> {
        self.write(move |tx| apply(tx, edit, None, now()))
            .await
            .map_err(|error| match error {
                super::Error::Rule(RuleError::InvalidTarget) => {
                    RuleError::Invalid("identity target").into()
                }
                other => other,
            })
    }
}

/// A merge or a rename must cover the entire live object. Never silently
/// accept only the first page, or new statements added after the review.
fn owners(tx: &mut Connection, entity: Id) -> Result<BTreeSet<Id>> {
    let rows = tx.rows(
        "SELECT DISTINCT source_id FROM entity_names WHERE entity_id=$1
         AND searchable=true AND role<>'mentions' AND role<>'observed_in' LIMIT 513",
        &[key(entity)],
    )?;
    rows.iter().map(|row| row.id("source_id")).collect()
}

fn target(tx: &mut Connection, id: Id) -> Result<Entity> {
    current_object(tx, id)?.ok_or_else(|| RuleError::InvalidTarget.into())
}

fn current_object(tx: &mut Connection, id: Id) -> Result<Option<Entity>> {
    let Some(source) = owners(tx, id)?.into_iter().next() else {
        return Ok(None);
    };
    let doc = store::get(tx, source)?;
    let Fact::Knowledge(k) = doc.fact else {
        return Err(RuleError::InvalidTarget.into());
    };
    let mut entity = k
        .current()
        .participant(id)
        .ok_or(RuleError::InvalidTarget)?
        .clone();
    // An alias has its own source. Copying it to every statement would
    // make it survive revocation of that source.
    entity.aliases.clear();
    Ok(Some(entity))
}

fn apply(
    tx: &mut Connection,
    edit: IdentityEdit,
    reason: Option<Evidence>,
    at: Timestamp,
) -> Result<IdentityResult> {
    let from = edit.from;
    let selected = edit
        .statements
        .iter()
        .map(|s| s.id)
        .collect::<BTreeSet<_>>();
    if selected.is_empty() || selected.len() > 512 || selected.len() != edit.statements.len() {
        return Err(RuleError::Invalid("identity selection").into());
    }
    let all = owners(tx, from)?;
    if all.len() > 512 {
        return Err(RuleError::Invalid("identity selection").into());
    }
    if !selected.is_subset(&all)
        || matches!(
            edit.action,
            IdentityAction::Merge { .. } | IdentityAction::Rename { .. }
        ) && selected != all
    {
        return Err(RuleError::StaleRevision.into());
    }
    let mut node = target(tx, from)?;
    match edit.action {
        IdentityAction::Split => {
            if all == selected || node.identity.is_some() {
                return Err(RuleError::InvalidTransition.into());
            }
            let operation = reason
                .as_ref()
                .map_or(edit.statements[0].version, |e| e.observation);
            node.anchor = Some(stable_id(
                "separate-object",
                &[&from.to_string(), &operation.to_string()],
            ));
        }
        IdentityAction::Merge { into } => {
            node = target(tx, into)?;
            if into == from {
                return Err(RuleError::InvalidTarget.into());
            }
        }
        IdentityAction::Rename { ref name, ref kind } => {
            node.freeze();
            if node.name == *name && kind.as_ref().is_none_or(|k| k == &node.kind) {
                return Err(RuleError::InvalidTransition.into());
            }
            node.name.clone_from(name);
            if let Some(kind) = kind {
                node.kind.clone_from(kind);
            }
            node.validate()?;
        }
        IdentityAction::Undo => {}
    }
    let mut statements = Vec::new();
    let mut restored = None;
    for statement in edit.statements {
        let doc = changes::revision(tx, statement.id, statement.version)?;
        let Fact::Knowledge(mut k) = doc.fact else {
            return Err(RuleError::InvalidTarget.into());
        };
        if k.current().validity != Validity::Active {
            return Err(RuleError::InvalidTransition.into());
        }
        if matches!(edit.action, IdentityAction::Undo) {
            let previous = k.undo_binding(from, at)?;
            if previous == from && selected != all {
                return Err(RuleError::InvalidTransition.into());
            }
            // A split leaves the original object available for further edits.
            // Do not restore its old name beside a newer one under the same id.
            let prior = k
                .current()
                .participant(previous)
                .ok_or(RuleError::InvalidTarget)?;
            if restored.is_none() && previous != from {
                restored = current_object(tx, previous)?;
            }
            let expected = restored.get_or_insert_with(|| prior.clone());
            if expected.id() != previous {
                return Err(RuleError::InvalidTransition.into());
            }
            if expected.name != prior.name || expected.kind != prior.kind {
                return Err(RuleError::StaleRevision.into());
            }
        } else {
            k.rebind(from, &node, reason.clone(), at)?;
        }
        let updated = Document::new(doc.id, Fact::Knowledge(k), at);
        store::put(tx, &updated)?;
        statements.push(StatementVersion {
            id: doc.id,
            version: updated.version,
        });
    }
    Ok(IdentityResult {
        node: restored.as_ref().unwrap_or(&node).id(),
        statements,
    })
}

struct Neighbour {
    id: Id,
    source: Option<Id>,
}

fn unique_neighbour(
    tx: &mut Connection,
    peer: Id,
    name: &str,
    predicate: &str,
) -> Result<Option<Neighbour>> {
    let rows = tx.rows(
        "SELECT DISTINCT a.source_id,a.entity_id FROM entity_names a JOIN entity_names b
         ON a.source_id=b.source_id WHERE a.role='subject' AND a.alias_name=$1
         AND a.searchable=true AND b.entity_id=$2 AND b.role='object' ORDER BY a.source_id LIMIT 33",
        &[store::string(&clumsies_memory::world::name_key(name)), key(peer)],
    )?;
    if rows.len() > 32 {
        return Ok(None);
    }
    let mut found: Option<Neighbour> = None;
    for row in rows {
        let Fact::Knowledge(k) = store::get(tx, row.id("source_id")?)?.fact else {
            continue;
        };
        if k.current().origin.is_explicit()
            && k.current()
                .meaning
                .claim
                .as_ref()
                .is_some_and(|c| c.predicate == predicate)
        {
            let id = row.id("entity_id")?;
            if found.as_ref().is_some_and(|n| n.id != id) {
                return Ok(None);
            }
            let source = k
                .current()
                .evidence
                .iter()
                .find(|e| e.relation == clumsies_memory::knowledge::Relation::Supports)
                .map(|e| e.observation);
            if found.is_none() || source.is_some() {
                found = Some(Neighbour { id, source });
            }
        }
    }
    Ok(found)
}
