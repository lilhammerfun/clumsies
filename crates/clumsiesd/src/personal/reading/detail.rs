use super::{Error, PAGE, Result, RuleError, Store, item, page, source, store};
use clumsies_bridge::library::{Availability, Detail, Event, Link, Page};
use clumsies_memory::{
    Id,
    experience::{episode_id, original_id},
    record::{Document, Fact},
};
use hawdb::Value;
use store::{Connection, Fields, Statements, key};

impl Store {
    pub async fn detail(&self, id: Id, offset: u32) -> Result<Detail> {
        self.read(move |tx| detail(tx, id, offset)).await
    }
}

fn detail(tx: &mut Connection, id: Id, offset: u32) -> Result<Detail> {
    let document = store::get(tx, id)?;
    let episode = match document.fact {
        Fact::Experience(_) => match store::fetch(tx, episode_id(id))? {
            Some(Document {
                fact: Fact::Episode(e),
                ..
            }) => Some(e),
            _ => None,
        },
        Fact::Knowledge(_) => None,
        _ => return Err(RuleError::InvalidTarget.into()),
    };
    let related = related(tx, &document, offset)?;
    let observations = events(tx, &document, offset)?;
    let sql = match document.fact {
        Fact::Knowledge(_) => {
            "SELECT r.content AS content FROM offers o
                    JOIN recalls r ON r.id=o.recall_id WHERE o.object_id=$1
                    ORDER BY o.recorded_at DESC,o.recall_id LIMIT $2 OFFSET $3"
        }
        _ => {
            "SELECT content FROM recalls WHERE experience=$1 ORDER BY recorded_at DESC,id LIMIT $2 OFFSET $3"
        }
    };
    let rows = tx.rows(
        sql,
        &[
            key(id),
            Value::Int((PAGE + 1) as i64),
            Value::Int(i64::from(offset)),
        ],
    )?;
    let recalls = rows
        .iter()
        .map(|r| Ok(serde_json::from_slice(r.bytes("content")?)?))
        .collect::<Result<Vec<_>>>()?;
    Ok(Detail {
        document,
        episode,
        related,
        observations,
        recalls: page(recalls, offset, PAGE),
    })
}

fn related(conn: &mut Connection, doc: &Document, offset: u32) -> Result<Page<Link>> {
    let ids = if matches!(doc.fact, Fact::Knowledge(_)) {
        store::outgoing(conn, doc.id, &["in_experience"])?
    } else {
        store::incoming(conn, doc.id, &["in_experience"])?
    };
    let mut out = Vec::new();
    for id in ids.into_iter().skip(offset as usize).take(PAGE + 1) {
        let Some(other) = store::fetch(conn, id)? else {
            continue;
        };
        if other.fact.deleted() {
            continue;
        }
        let (k, experience) = match (&doc.fact, &other.fact) {
            (Fact::Knowledge(k), Fact::Experience(_)) => (k, other.id),
            (Fact::Experience(_), Fact::Knowledge(k)) => (k, doc.id),
            _ => return Err(Error::Integrity),
        };
        let evidence = k
            .current()
            .evidence
            .iter()
            .find(|e| e.experience == experience);
        out.push(Link {
            item: item(&other)?,
            relation: evidence.map(|e| e.relation),
            event: evidence.map(|e| e.observation),
        });
    }
    out.sort_by_key(|a| std::cmp::Reverse(a.item.at));
    Ok(page(out, offset, PAGE))
}

fn events(conn: &mut Connection, doc: &Document, offset: u32) -> Result<Page<Event>> {
    let ids = if matches!(doc.fact, Fact::Experience(_)) {
        let rows = conn.rows(
            "SELECT id FROM records
             WHERE parent=$1 AND kind='observation' AND deleted=false
             ORDER BY occurred,seq LIMIT $2 OFFSET $3",
            &[
                key(doc.id),
                Value::Int((PAGE + 1) as i64),
                Value::Int(i64::from(offset)),
            ],
        )?;
        rows.iter()
            .map(|r| r.id("id"))
            .collect::<Result<Vec<_>>>()?
    } else {
        store::outgoing(
            conn,
            doc.id,
            &["supported_by", "contradicted_by", "qualified_by"],
        )?
        .into_iter()
        .skip(offset as usize)
        .take(PAGE + 1)
        .collect()
    };
    let mut out = Vec::new();
    for id in ids {
        let Some(event) = store::fetch(conn, id)? else {
            continue;
        };
        let Fact::Observation(o) = event.fact else {
            continue;
        };
        let raw = conn.one(
            "SELECT version,deleted FROM records WHERE id=$1",
            &[key(original_id(event.id))],
        )?;
        let deleted = raw
            .as_ref()
            .map(|r| r.flag("deleted"))
            .transpose()?
            .unwrap_or(false);
        let original_version = raw
            .as_ref()
            .filter(|_| !deleted)
            .map(|r| r.id("version"))
            .transpose()?;
        let availability = if deleted {
            Availability::Discarded
        } else {
            source::availability(o.coverage, original_version)
        };
        out.push(Event {
            id: event.id,
            version: event.version,
            observation: o,
            availability,
            original_version,
        });
    }
    Ok(page(out, offset, PAGE))
}
