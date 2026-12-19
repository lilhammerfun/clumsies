//! A grant replaces the authorized evidence set in the same transaction.
//! The preview retains only identifiers and versions, never source text.
use super::{
    Connection, Error, Fields, Result, Statements, Store, clear_analysis, decode, fetch, key,
    save_settings, settings,
};
use clumsies_bridge::settings::{ExtractionGrant, HistoryPreview};
use clumsies_memory::{
    Id, RuleError,
    experience::{Actor, Coverage, episode_id, original_id},
    record::Fact,
    stable_id,
};
use hawdb::Value;
use std::collections::BTreeSet;

#[derive(Default)]
pub(in crate::personal) struct History {
    pub conversations: usize,
    messages: Vec<Evidence>,
}

struct Evidence {
    event: Id,
    revision: Id,
    original: Id,
    priority: f64,
}

impl History {
    pub fn len(&self) -> usize {
        self.messages.len()
    }

    fn snapshot(&self, version: Id) -> Id {
        self.messages.iter().fold(version, |previous, item| {
            stable_id(
                "extraction_history",
                &[
                    &previous.to_string(),
                    &item.event.to_string(),
                    &item.revision.to_string(),
                    &item.original.to_string(),
                ],
            )
        })
    }

    fn enqueue(self, tx: &mut Connection) -> Result<()> {
        for item in self.messages {
            if unchanged(tx, item.event, item.revision)?
                && unchanged(tx, original_id(item.event), item.original)?
            {
                tx.exec("INSERT INTO analysis_queue(event_id,version,priority,attempts,next_at) VALUES($1,$2,$3,0,0)",
                     &[key(item.event), key(item.revision), Value::Float(item.priority)])?;
            }
        }
        Ok(())
    }
}

fn unchanged(tx: &mut Connection, id: Id, revision: Id) -> Result<bool> {
    Ok(tx
        .one(
            "SELECT id FROM records WHERE id=$1 AND version=$2 AND deleted=false",
            &[key(id), key(revision)],
        )?
        .is_some())
}

/// Remove pending work and reusable evidence only for disconnected hosts.
/// The host name is part of the observation, not the queue entry.
pub(super) fn cancel_hosts(tx: &mut Connection, removed: &[&str]) -> Result<()> {
    let mut after = 0;
    loop {
        let rows = tx.rows(
            "SELECT r.id, r.version, r.seq, r.content, r.digest, r.compressed
             FROM analysis_queue q JOIN records r ON q.event_id=r.id
             WHERE r.seq>$1 ORDER BY r.seq LIMIT 128",
            &[Value::Int(after)],
        )?;
        if rows.is_empty() {
            return Ok(());
        }
        for row in rows {
            after = row.int("seq")?;
            let doc = decode(&row)?;
            if let Fact::Observation(event) = doc.fact
                && removed.contains(&event.source.host.as_str())
            {
                tx.exec(
                    "DELETE FROM analysis_queue WHERE event_id=$1",
                    &[key(doc.id)],
                )?;
            }
        }
    }
}

fn eligible(tx: &mut Connection, unprocessed: bool) -> Result<History> {
    let mut after = 0;
    let mut conversations = BTreeSet::new();
    let mut messages = Vec::new();
    loop {
        let rows = tx.rows(
            "SELECT id,version,seq,content,digest,compressed FROM records
             WHERE seq>$1 AND kind='observation' AND actor='user' AND deleted=false
             ORDER BY seq LIMIT 128",
            &[Value::Int(after)],
        )?;
        if rows.is_empty() {
            break;
        }
        for row in rows {
            after = row.int("seq")?;
            if unprocessed
                && tx
                    .one(
                        "SELECT event_id FROM analysis_queue WHERE event_id=$1",
                        &[key(row.id("id")?)],
                    )?
                    .is_some()
            {
                continue;
            }
            let doc = decode(&row)?;
            let Fact::Observation(event) = doc.fact else {
                continue;
            };
            if event.actor != Actor::User || event.coverage != Coverage::Full {
                continue;
            }
            let Some(original) = tx.one(
                "SELECT version FROM records WHERE id=$1 AND kind='original' AND parent=$2 AND deleted=false",
                &[key(original_id(doc.id)),key(event.experience)],
            )? else { continue };
            let Some(episode) = fetch(tx, episode_id(event.experience))? else {
                continue;
            };
            if !matches!(episode.fact, Fact::Episode(e) if e.sources.contains(&doc.id)) {
                continue;
            }
            conversations.insert(event.experience);
            messages.push(Evidence {
                event: doc.id,
                revision: doc.version,
                original: original.id("version")?,
                priority: event.significance().score().unwrap_or_default(),
            });
        }
    }
    Ok(History {
        conversations: conversations.len(),
        messages,
    })
}

fn outstanding(tx: &mut Connection) -> Result<(History, Id)> {
    let prefs = settings(tx)?;
    if !(prefs.values.observe
        && prefs.values.keep_originals
        && prefs.extraction.is_some_and(|grant| grant.enabled))
    {
        return Err(Error::Denied);
    }
    let history = eligible(tx, true)?;
    let snapshot = history.snapshot(prefs.version);
    Ok((history, snapshot))
}

impl Store {
    pub async fn preview_history(&self) -> Result<HistoryPreview> {
        self.read(|tx| {
            let (history, snapshot) = outstanding(tx)?;
            Ok(HistoryPreview {
                snapshot,
                conversations: history.conversations,
                messages: history.len(),
            })
        })
        .await
    }

    pub async fn process_history(&self, expected: Id) -> Result<()> {
        self.write(move |tx| {
            let (history, snapshot) = outstanding(tx)?;
            if expected != snapshot {
                return Err(Error::Service(clumsies_bridge::api::Problem::new(
                    "history_changed",
                    "可处理的对话已有变化，请重新确认。",
                )));
            }
            history.enqueue(tx)
        })
        .await
    }

    pub async fn history(&self) -> Result<History> {
        self.read(|tx| eligible(tx, false)).await
    }

    pub async fn set_extraction(
        &self,
        expected: Id,
        grant: Option<ExtractionGrant>,
        history: History,
    ) -> Result<()> {
        self.write(move |tx| {
            let mut prefs = settings(tx)?;
            if prefs.version != expected {
                return Err(RuleError::StaleRevision.into());
            }
            if grant.is_some_and(|g| g.enabled)
                && !(prefs.values.observe && prefs.values.keep_originals)
            {
                return Err(Error::Denied);
            }
            clear_analysis(tx)?;
            if grant.is_some_and(|g| g.enabled) {
                history.enqueue(tx)?;
            }
            prefs.extraction = grant;
            save_settings(tx, prefs)?;
            Ok(())
        })
        .await
    }

    pub async fn extraction_counts(&self) -> Result<(i64, i64)> {
        self.read(|tx| {
            Ok((
                tx.count(
                    "SELECT count(*) AS n FROM analysis_queue WHERE attempts>=0 AND attempts<4",
                    &[],
                )?,
                tx.count(
                    "SELECT count(*) AS n FROM analysis_queue WHERE attempts>=4",
                    &[],
                )?,
            ))
        })
        .await
    }

    pub async fn retry_extraction(&self, expected: Id) -> Result<()> {
        self.write(move |tx| {
            let current = settings(tx)?;
            if expected != current.version {
                return Err(RuleError::StaleRevision.into());
            }
            if !current.extraction.is_some_and(|grant| grant.enabled) {
                return Err(Error::Denied);
            }
            tx.exec(
                "UPDATE analysis_queue SET attempts=0,next_at=0 WHERE attempts>=4",
                &[],
            )
        })
        .await
    }
}
