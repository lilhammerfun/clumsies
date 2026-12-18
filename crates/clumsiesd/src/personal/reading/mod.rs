//! Owner-facing, bounded projections. Source pages and relationships are
//! resolved on demand instead of loading a transcript or the entire graph.
mod detail;
mod entities;
mod graph;
mod provided;
mod source;

use super::{
    Error, Result,
    store::{self, Store},
};
use clumsies_bridge::library::{Collection, Item, Page, Query};
use clumsies_memory::{
    RuleError,
    experience::episode_id,
    record::{Document, Fact, Kind},
    text,
};
use hawdb::Value;
use std::collections::HashSet;
use store::{Connection, Statements};

const PAGE: usize = 30;

fn page<T>(mut items: Vec<T>, offset: u32, limit: usize) -> Page<T> {
    let next = (items.len() > limit).then(|| offset.saturating_add(limit as u32));
    items.truncate(limit);
    Page { items, next }
}

impl Store {
    pub async fn query(&self, query: Query) -> Result<Page<Item>> {
        if query.text.len() > 1024 {
            return Err(RuleError::Invalid("search length").into());
        }
        self.read(move |conn| lookup(conn, &query)).await
    }
}

fn lookup(conn: &mut Connection, query: &Query) -> Result<Page<Item>> {
    let limit = match query.limit {
        0 => PAGE,
        n => (n as usize).min(80),
    };
    let filter = match query.collection {
        Collection::Memories => "kind='knowledge' AND status<>'revoked'",
        // A named project can be the subject of a fact, the location
        // of a conversation, or the scope of an instruction. Only
        // the last one limits a personal preference to that project.
        Collection::AboutMe => {
            "kind='knowledge' AND status='active' AND only_here=false AND
            ((descriptive=false AND application IN ('unbound','context','all_projects')) OR
            (descriptive=true AND id IN (SELECT source_id FROM entity_names
               WHERE role='subject' AND entity_kind='person' AND alias_name='本人')))"
        }
        Collection::Facts => "kind='knowledge' AND status<>'revoked' AND descriptive=true",
        Collection::Instructions => "kind='knowledge' AND status<>'revoked' AND descriptive=false",
        Collection::Pending => "kind='knowledge' AND status IN ('candidate','needs_clarification')",
        Collection::Inferred => "kind='knowledge' AND status<>'revoked' AND explicit_rule=false",
        Collection::Explicit => "kind='knowledge' AND status<>'revoked' AND explicit_rule=true",
        Collection::Revoked => "kind='knowledge' AND status='revoked'",
        Collection::Activity => "kind='knowledge'",
        Collection::Portrait => {
            "kind='knowledge' AND status='active' AND only_here=false AND descriptive=false"
        }
        Collection::Experiences => "kind='experience'",
        Collection::Search => "kind IN ('knowledge','experience')",
    };
    let docs = if query.text.trim().is_empty() {
        let order = match query.collection {
            Collection::Experiences => "occurred DESC, seq DESC",
            Collection::Portrait => "explicit_rule DESC, changed DESC, id",
            _ => "changed DESC, seq DESC",
        };
        let sql = format!(
            "SELECT id,version,content,digest,compressed FROM records
             WHERE deleted=false AND {filter} ORDER BY {order} LIMIT $1 OFFSET $2"
        );
        conn.rows(
            &sql,
            &[
                Value::Int((limit + 1) as i64),
                Value::Int(i64::from(query.offset)),
            ],
        )?
        .iter()
        .map(store::decode)
        .collect::<Result<Vec<_>>>()?
    } else {
        find(conn, query, filter, limit)?
    };
    let mut items = Vec::with_capacity(docs.len());
    for doc in docs {
        let mut entry = item(&doc)?;
        if entry.kind == Kind::Experience
            && let Some(Document {
                fact: Fact::Episode(episode),
                ..
            }) = store::fetch(conn, episode_id(doc.id))?
        {
            if !episode.mixed_projects && episode.observed_in.is_some() {
                entry.application = Some(clumsies_memory::world::ProjectScope::Unspecified {
                    observed_in: episode.observed_in,
                });
            }
            entry.description = episode
                .feedback
                .or(episode.outcome)
                .or(episode.action)
                .unwrap_or_default();
        }
        items.push(entry);
    }
    Ok(page(items, query.offset, limit))
}

fn find(conn: &mut Connection, query: &Query, filter: &str, limit: usize) -> Result<Vec<Document>> {
    let mut seen = HashSet::new();
    let mut docs = Vec::new();
    let mut offset = query.offset;
    let sql = format!(
        "SELECT id,version,content,digest,compressed FROM records WHERE id=$1 AND deleted=false AND {filter}"
    );
    let mut candidates = Vec::new();
    // Owner search by a canonical name or an unambiguous alias reaches all
    // statements about that entity even if their wording omits the name.
    if !matches!(query.collection, Collection::Experiences) {
        let catalog = super::world::Catalog::load(conn, &query.text, None)?;
        for e in catalog
            .mentions(&query.text)
            .into_iter()
            .filter(|e| {
                !matches!(e.kind.as_str(), "activity" | "format" | "alias") && e.name != "本人"
            })
            .take(4)
        {
            candidates.extend(entities::statements(conn, e.id(), 0, 64)?);
        }
    }
    candidates.extend(store::keywords(conn, &query.text, 1000)?);
    for id in candidates {
        let mut keys = Vec::new();
        let Some(doc) = store::fetch(conn, id)? else {
            continue;
        };
        match doc.fact {
            Fact::Episode(ref e) => keys.push(e.experience),
            Fact::Knowledge(_) | Fact::Experience(_) => keys.push(id),
            _ => continue,
        }
        if query.collection == Collection::Search && doc.fact.kind() != Kind::Knowledge {
            keys.extend(store::incoming(conn, keys[0], &["in_experience"])?);
        }
        for key in keys {
            if !seen.insert(key) {
                continue;
            }
            if let Some(row) = conn.one(&sql, &[store::key(key)])? {
                if offset > 0 {
                    offset -= 1;
                    continue;
                }
                docs.push(store::decode(&row)?);
                if docs.len() > limit {
                    return Ok(docs);
                }
            }
        }
    }
    Ok(docs)
}

fn item(doc: &Document) -> Result<Item> {
    match &doc.fact {
        Fact::Knowledge(k) => {
            let r = k.current();
            let m = &r.meaning;
            let previous = k.history().last().and_then(|earlier| {
                let old = &earlier.meaning;
                if old.statement != m.statement {
                    Some(text::short(&old.statement, 144))
                } else if old.claim.as_ref().map(|c| &c.application)
                    != m.claim.as_ref().map(|c| &c.application)
                {
                    Some(
                        old.claim
                            .as_ref()
                            .map(|c| c.application.display())
                            .unwrap_or_else(|| "适用项目未指定".into()),
                    )
                } else if old.scope != m.scope {
                    Some(old.scope.clone())
                } else {
                    None
                }
            });
            Ok(Item {
                id: doc.id,
                version: doc.version,
                kind: Kind::Knowledge,
                title: m.title.clone(),
                description: text::short(&m.statement, 216),
                topic: m.topic.clone(),
                at: doc.changed_at,
                previous,
                scope: Some(m.scope.clone()),
                application: m.claim.as_ref().map(|c| c.application.clone()),
                predicate: m.claim.as_ref().map(|c| c.predicate.clone()),
                only_here: m.only_here,
                origin: Some(r.origin),
                validity: Some(r.validity),
                protected: k.retention().protected,
                support: k.support_count() as u32,
            })
        }
        Fact::Experience(e) => Ok(Item {
            id: doc.id,
            version: doc.version,
            kind: Kind::Experience,
            title: e.goal.clone(),
            description: String::new(),
            topic: e.host.clone(),
            at: e.started_at,
            previous: None,
            scope: None,
            application: None,
            predicate: None,
            only_here: false,
            origin: None,
            validity: None,
            protected: e.protected,
            support: 0,
        }),
        _ => Err(Error::Missing),
    }
}
