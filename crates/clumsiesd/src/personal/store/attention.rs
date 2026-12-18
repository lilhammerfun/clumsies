//! Rebuildable, account-local index. Only observations carry signals.
//! A statement references them without copying the speaker's text or giving
//! a second vote to the same episode. Cloud changes go through replace too.
use super::{Connection, Fields, Result, Statements, decode, fetch, key, offers::JournalEntry};
use clumsies_memory::{
    Id, Timestamp,
    knowledge::{Knowledge, Relation},
    record::{Document, Fact, Kind},
    retention::Retention,
    salience::{MemoryState, Observations},
};
use hawdb::Value;
use std::collections::{BTreeMap, BTreeSet};

pub(super) fn install(tx: &mut Connection) -> Result<()> {
    tx.exec(
        "CREATE TABLE memory_events (
        source_id TEXT NOT NULL, event_id TEXT NOT NULL, experience TEXT NOT NULL,
        observed_at BIGINT, signal BYTEA, PRIMARY KEY (source_id,event_id))",
        &[],
    )?;
    let mut after = 0;
    loop {
        let rows = tx.rows(
            "SELECT seq,id,version,content,digest,compressed FROM records
             WHERE seq>$1 AND deleted=false AND kind IN ('observation','knowledge')
             ORDER BY seq LIMIT 64",
            &[Value::Int(after)],
        )?;
        for row in &rows {
            after = row.int("seq")?;
            replace(tx, &decode(row)?)?;
        }
        if rows.len() < 64 {
            return Ok(());
        }
    }
}

pub(super) fn replace(tx: &mut Connection, doc: &Document) -> Result<()> {
    if !matches!(doc.fact.kind(), Kind::Knowledge | Kind::Observation) {
        return Ok(());
    }
    tx.exec(
        "DELETE FROM memory_events WHERE source_id=$1",
        &[key(doc.id)],
    )?;
    match &doc.fact {
        Fact::Observation(o) => {
            tx.exec(
                "INSERT INTO memory_events(source_id,event_id,experience,observed_at,signal)
                     VALUES($1,$1,$2,$3,$4)",
                &[
                    key(doc.id),
                    key(o.experience),
                    Value::Int(o.occurred_at.unwrap_or(o.seen_at)),
                    Value::Binary(serde_json::to_vec(&o.significance())?),
                ],
            )?;
        }
        Fact::Knowledge(k) => {
            let mut seen = BTreeSet::new();
            for e in &k.current().evidence {
                if e.relation == Relation::Supports && seen.insert(e.observation) {
                    tx.exec(
                        "INSERT INTO memory_events(source_id,event_id,experience) VALUES($1,$2,$3)",
                        &[key(doc.id), key(e.observation), key(e.experience)],
                    )?;
                }
            }
        }
        _ => {}
    }
    Ok(())
}

/// Re-evaluate only the episode and current claims supported by this event.
/// A classifier is not an independent experience or an additional citation.
pub(in crate::personal) fn refresh(
    tx: &mut Connection,
    event: Id,
    experience: Id,
    strength: f64,
    at: Timestamp,
) -> Result<()> {
    let episode_id = clumsies_memory::experience::episode_id(experience);
    if let Some(Document {
        fact: Fact::Episode(mut episode),
        ..
    }) = fetch(tx, episode_id)?
        && episode.sources.contains(&event)
        && strength > episode.retention.strength
    {
        episode.retention.strength = strength;
        super::put(tx, &Document::new(episode_id, Fact::Episode(episode), at))?;
    }
    for row in tx.rows(
        "SELECT source_id FROM memory_events WHERE event_id=$1 AND source_id<>$1",
        &[key(event)],
    )? {
        let id = row.id("source_id")?;
        let Some(Document {
            fact: Fact::Knowledge(mut claim),
            ..
        }) = fetch(tx, id)?
        else {
            continue;
        };
        let previous = claim.retention();
        rebuild_retention(tx, &mut claim)?;
        if previous != claim.retention() {
            super::put(tx, &Document::new(id, Fact::Knowledge(claim), at))?;
        }
    }
    Ok(())
}

/// Use only indexed observation signals. Rebuilding after a deletion or
/// out-of-order import never needs to open the original conversation.
pub(in crate::personal) fn rebuild_retention(tx: &mut Connection, k: &mut Knowledge) -> Result<()> {
    let events = k
        .current()
        .evidence
        .iter()
        .filter(|e| e.relation == Relation::Supports)
        .map(|e| key(e.observation))
        .collect::<Vec<_>>();
    let mut signals = BTreeMap::new();
    for batch in events.chunks(256) {
        let slots = (1..=batch.len())
            .map(|i| format!("${i}"))
            .collect::<Vec<_>>()
            .join(",");
        let rows = tx.rows(
            &format!(
                "SELECT event_id,experience,observed_at,signal FROM memory_events
             WHERE source_id = event_id AND source_id IN ({slots}) AND observed_at IS NOT NULL"
            ),
            batch,
        )?;
        for row in rows {
            signals.insert(
                row.id("event_id")?,
                (
                    row.id("experience")?,
                    row.int("observed_at")?,
                    serde_json::from_slice(row.bytes("signal")?)?,
                ),
            );
        }
    }
    k.rebuild_retention(|event| signals.get(&event).copied());
    Ok(())
}

#[derive(Clone, Copy)]
enum Subject {
    Node(Id),
    Meaning(Id),
}
impl Subject {
    fn filter(self, column: &str) -> (String, Value) {
        match self {
            // A statement can rebind a name after its observation was saved.
            // Prefer that attribution only for the same name in that event.
            // Other direct mentions in the message still count individually.
            Self::Node(id) => (
                format!(
                    "{column} IN (SELECT source_id FROM entity_names WHERE entity_id=$1
                    AND searchable=true AND role<>'observed_in'
                    AND (role<>'mentions' OR source_id NOT IN
                        (SELECT m.event_id FROM memory_events m
                         JOIN entity_names mention ON mention.source_id=m.event_id
                         JOIN entity_names claim ON claim.source_id=m.source_id
                         WHERE mention.entity_id=$1 AND mention.role='mentions'
                         AND m.source_id<>m.event_id AND claim.role<>'observed_in'
                         AND claim.alias_name=mention.alias_name)))"
                ),
                key(id),
            ),
            Self::Meaning(id) => (format!("{column}=$1"), key(id)),
        }
    }
}

pub(in crate::personal) fn node_state(tx: &mut Connection, id: Id) -> Result<Option<MemoryState>> {
    let subject = Subject::Node(id);
    let history = observations(tx, subject, false)?;
    let Some(retention) = history.retention() else {
        return Ok(None);
    };
    Ok(Some(history.state(
        retention,
        crate::personal::now(),
        last_recall(tx, subject)?,
    )))
}

pub(in crate::personal) fn meaning_state(
    tx: &mut Connection,
    id: Id,
    retention: Retention,
) -> Result<MemoryState> {
    let subject = Subject::Meaning(id);
    let history = observations(tx, subject, false)?;
    Ok(history.state(retention, crate::personal::now(), last_recall(tx, subject)?))
}

pub(in crate::personal) fn familiarity(tx: &mut Connection, id: Id, at: Timestamp) -> Result<f64> {
    let history = observations(tx, Subject::Node(id), true)?;
    Ok(history.retention().map_or(0., |r| r.remaining(at)))
}

/// A checkout is not a mention. A missing observation during incremental
/// sync contributes nothing until the corresponding event is available.
fn observations(tx: &mut Connection, subject: Subject, bounded: bool) -> Result<Observations> {
    let (selector, id) = subject.filter("a.source_id");
    // A source can appear on several edges. Rank distinct observations
    // before bounding the agent's view. The owner still sees all episodes.
    let limit = if bounded {
        "ORDER BY e.observed_at DESC,e.event_id LIMIT 64"
    } else {
        ""
    };
    let rows=tx.rows(&format!(
        "SELECT DISTINCT e.event_id,e.experience,e.observed_at,e.signal FROM memory_events a
         JOIN memory_events e ON e.source_id=a.event_id AND e.event_id=a.event_id AND e.experience=a.experience
         JOIN records x ON x.id=e.experience AND x.kind='experience' AND x.deleted=false
         WHERE {selector} AND e.observed_at IS NOT NULL {limit}"), &[id])?;
    let mut events = Observations::default();
    for row in rows {
        events.add(
            row.id("experience")?,
            row.int("observed_at")?,
            serde_json::from_slice(row.bytes("signal")?)?,
        );
    }
    Ok(events)
}

// An offer of a previous interpretation cannot be credited to a
// replacement, even if the two share a document ID.
fn last_recall(tx: &mut Connection, subject: Subject) -> Result<Option<Timestamp>> {
    let (selector, id) = subject.filter("o.object_id");
    let mut offset = 0;
    let mut versions = std::collections::HashMap::new();
    loop {
        let rows = tx.rows(
            &format!(
                "SELECT o.object_id,o.recorded_at,r.content FROM offers o
             JOIN recalls r ON r.id=o.recall_id WHERE {selector}
             ORDER BY o.recorded_at DESC,o.recall_id,o.object_id LIMIT 16 OFFSET $2"
            ),
            &[id.clone(), Value::Int(offset)],
        )?;
        for row in &rows {
            let source = row.id("object_id")?;
            if let std::collections::hash_map::Entry::Vacant(e) = versions.entry(source)
                && let Some(Document {
                    fact: Fact::Knowledge(k),
                    ..
                }) = fetch(tx, source)?
            {
                e.insert(k.current().id);
            }
            let journal: JournalEntry = serde_json::from_slice(row.bytes("content")?)?;
            if journal.proofs.iter().any(|p| {
                !p.historical
                    && p.reference.id == source
                    && p.meaning_version.is_some()
                    && p.meaning_version.as_ref() == versions.get(&source)
            }) {
                return Ok(Some(row.int("recorded_at")?));
            }
        }
        if rows.len() < 16 {
            return Ok(None);
        }
        offset += 16;
    }
}
