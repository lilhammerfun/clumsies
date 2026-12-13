//! Owner-facing, bounded projections. Source pages and relationships are
//! resolved on demand instead of loading a transcript or the entire graph.
mod detail;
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
        self.read(move |conn| {
            let limit = match query.limit {
                0 => PAGE,
                n => (n as usize).min(80),
            };
            let filter = match query.collection {
                Collection::Memories => "kind='knowledge' AND status<>'revoked'",
                Collection::Inferred => {
                    "kind='knowledge' AND status<>'revoked' AND explicit_rule=false"
                }
                Collection::Explicit => {
                    "kind='knowledge' AND status<>'revoked' AND explicit_rule=true"
                }
                Collection::Revoked => "kind='knowledge' AND status='revoked'",
                Collection::Activity => "kind='knowledge'",
                Collection::Portrait => "kind='knowledge' AND status='active' AND only_here=false",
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
                find(conn, &query, filter, limit)?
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
                    entry.description = episode
                        .feedback
                        .or(episode.outcome)
                        .or(episode.action)
                        .unwrap_or_default();
                }
                items.push(entry);
            }
            Ok(page(items, query.offset, limit))
        })
        .await
    }
}

fn find(conn: &mut Connection, query: &Query, filter: &str, limit: usize) -> Result<Vec<Document>> {
    let mut seen = HashSet::new();
    let mut docs = Vec::new();
    let mut offset = query.offset;
    let sql = format!(
        "SELECT id,version,content,digest,compressed FROM records WHERE id=$1 AND deleted=false AND {filter}"
    );
    for id in store::keywords(conn, &query.text, 1000)? {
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
            only_here: false,
            origin: None,
            validity: None,
            protected: e.protected,
            support: 0,
        }),
        _ => Err(Error::Missing),
    }
}
