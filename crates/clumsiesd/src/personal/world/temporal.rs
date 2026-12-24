//! Chronicle resolves the two time intervals after the caller has proved
//! these assertions are mutually exclusive in the same context.
use chronicle_core::{
    pipeline::temporal::{expire_new_edge_against_candidates, resolve_edge_contradictions},
    types::EntityEdge,
};
use chrono::DateTime;
use clumsies_memory::{Timestamp, knowledge::Revision};

fn edge(r: &Revision) -> Option<EntityEdge> {
    let mut e = EntityEdge::new(
        r.meaning.key().to_string(),
        r.id.to_string(),
        "ASSERTS".into(),
        r.meaning.statement.clone(),
        String::new(),
    );
    let period = r.time();
    e.valid_at = Some(DateTime::from_timestamp_millis(period.valid_at)?);
    e.created_at = DateTime::from_timestamp_millis(period.recorded_at)?;
    e.invalid_at = period.invalid_at.and_then(DateTime::from_timestamp_millis);
    e.expired_at = period.expired_at.and_then(DateTime::from_timestamp_millis);
    Some(e)
}

pub(in crate::personal) fn closes(
    previous: &Revision,
    next: &Revision,
    now: Timestamp,
) -> Option<Timestamp> {
    let at = DateTime::from_timestamp_millis(now)?;
    let old = edge(previous)?;
    let current = edge(next)?;
    resolve_edge_contradictions(&current, vec![old], at)
        .first()?
        .invalid_at
        .map(|t| t.timestamp_millis())
}

pub(in crate::personal) fn expired_before(
    late: &Revision,
    newer: &[Revision],
    now: Timestamp,
) -> Option<Timestamp> {
    if newer.is_empty() {
        return None;
    }
    let at = DateTime::from_timestamp_millis(now)?;
    let mut old = edge(late)?;
    let candidates = newer.iter().map(edge).collect::<Option<Vec<_>>>()?;
    expire_new_edge_against_candidates(&mut old, &candidates, at);
    old.invalid_at.map(|t| t.timestamp_millis())
}
