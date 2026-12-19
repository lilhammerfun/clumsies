//! Priority-based extraction from authorized, retained evidence. Queue entries
//! contain only keys. A completed entry may provide independent corroboration
//! until permissions change or the underlying event is removed.

use super::{Material, Services};
#[cfg(test)]
mod tests;
use crate::personal::{
    Error, Result,
    index::{Candidate, Index},
    learning, now,
    store::{self, Connection, Fields, Statements, Store, key},
};
use clumsies_bridge::api::Proposal;
use clumsies_memory::{
    Id, RuleError,
    experience::{Actor, Coverage, episode_id, original_id},
    record::Fact,
    text,
};
use hawdb::Value;
use std::time::{Duration, Instant};

#[derive(Clone)]
struct Job {
    event: Id,
    settings: Id,
    attempts: i64,
    revisions: Vec<(Id, Id)>,
    materials: Vec<Material>,
    place: Option<Id>,
    application: Option<String>,
    ambiguous: bool,
    local_models: bool,
    feedback_allowed: bool,
}

impl Services {
    /// One worker per active profile. No database handle survives model I/O.
    pub async fn extract_next(&self, db: &Store, index: Option<&Index>) -> Result<bool> {
        let Some(endpoint) = &self.extractor else {
            return Ok(false);
        };
        let scope = endpoint.extraction_scope();
        let Some(mut job) = db.write(move |tx| select(tx, scope)).await? else {
            return Ok(false);
        };
        let query = job.materials[0].user.clone();
        if job.ambiguous {
            // Background feedback consent only covers new host replies.
            // It never permits replaying a historical message for disambiguation.
            if let Some(judge) = self
                .judge
                .as_ref()
                .filter(|_| job.feedback_allowed && !self.background_judge())
            {
                let timeout = Duration::from_millis(300);
                let decision = tokio::time::timeout(timeout, judge.distinguishes(&query)).await;
                match decision {
                    Ok(Ok(true)) => {}
                    Ok(Ok(false)) => {
                        db.write(move |tx| finish(tx, job, Some(vec![]))).await?;
                        return Ok(true);
                    }
                    _ => {
                        db.write(move |tx| finish(tx, job, None)).await?;
                        return Ok(true);
                    }
                }
            }
            // Never pool corroborating episodes to guess a homonym.
            let snapshot = job.clone();
            if !db.read(move |tx| current(tx, &snapshot)).await? {
                return Ok(true);
            }
        } else {
            let hints = if let Some(index) = index
                && job.local_models
            {
                index
                    .search(
                        query,
                        false,
                        true,
                        Instant::now() + Duration::from_millis(120),
                    )
                    .await
                    .unwrap_or_default()
            } else {
                vec![]
            };
            let Some(ready) = db.read(move |tx| related(tx, job, &hints)).await? else {
                return Ok(true);
            };
            job = ready;
        }
        let response = match endpoint.extract(&job.materials).await {
            Ok(mut output) => {
                if output.entities.len() >= 2 {
                    let snapshot = job.clone();
                    // Consent and every selected revision must still be live
                    // before a second disclosure, not just at commit time.
                    if !db.read(move |tx| current(tx, &snapshot)).await? {
                        return Ok(true);
                    }
                    endpoint
                        .relations(&job.materials[..1], &output.entities)
                        .await
                        .map(|facts| {
                            output.proposals.extend(facts);
                            output.proposals
                        })
                } else {
                    Ok(output.proposals)
                }
            }
            Err(error) => Err(error),
        };
        let failure = response.as_ref().err().map(|e| e.problem().code);
        db.write(move |tx| finish(tx, job, response.ok())).await?;
        if let Some(code) = failure {
            tracing::warn!(%code,"memory extraction deferred");
        }
        Ok(true)
    }
}

fn select(tx: &mut Connection, scope: Id) -> Result<Option<Job>> {
    let settings = store::settings(tx)?;
    if !settings.values.observe
        || !settings
            .extraction
            .is_some_and(|g| g.enabled && g.scope == scope)
        || !settings.values.keep_originals
    {
        return Ok(None);
    }
    let Some(row) = tx.one(
        "SELECT event_id,version,attempts FROM analysis_queue
         WHERE attempts>=0 AND attempts<4 AND next_at<=$1
         ORDER BY priority DESC,next_at LIMIT 1",
        &[Value::Int(now())],
    )?
    else {
        return Ok(None);
    };
    let event = row.id("event_id")?;
    let mut job = Job {
        event,
        settings: settings.version,
        attempts: row.int("attempts")?,
        materials: Vec::new(),
        place: None,
        application: None,
        ambiguous: false,
        local_models: settings.values.local_models,
        feedback_allowed: settings.values.external_analysis,
        revisions: Vec::new(),
    };
    if !append(tx, &mut job, event, row.id("version")?)? {
        tx.exec(
            "DELETE FROM analysis_queue WHERE event_id=$1",
            &[key(event)],
        )?;
        return Ok(None);
    }
    Ok(Some(job))
}

/// Rank only matching, previously authorized evidence. Search similarity
/// never adds a transcript to the permitted set, or establishes identity.
fn related(tx: &mut Connection, mut job: Job, hints: &[Candidate]) -> Result<Option<Job>> {
    if !current(tx, &job)? {
        return Ok(None);
    }
    let query = job.materials.first().ok_or(Error::Integrity)?.user.clone();
    let mut candidates = store::keywords(tx, &query, 12)?;
    let mut ranked = Vec::new();
    for hint in hints.iter().filter(|h| !h.neighbor).take(12) {
        let Some(doc) = store::fetch(tx, hint.id)?.filter(|d| d.version == hint.version) else {
            continue;
        };
        match doc.fact {
            Fact::Experience(_) => ranked.push(doc.id),
            Fact::Episode(e) => ranked.push(e.experience),
            Fact::Knowledge(k)
                if k.current().validity == clumsies_memory::knowledge::Validity::Active =>
            {
                ranked.extend(
                    k.current()
                        .evidence
                        .iter()
                        .filter(|e| e.relation == clumsies_memory::knowledge::Relation::Supports)
                        .take(8)
                        .map(|e| e.experience),
                );
            }
            _ => {}
        }
    }
    candidates.sort_by_key(|id| ranked.iter().position(|x| x == id).unwrap_or(usize::MAX));
    for candidate in candidates {
        let Some(doc) = store::fetch(tx, candidate)? else {
            continue;
        };
        let Fact::Experience(_) = doc.fact else {
            continue;
        };
        if job
            .materials
            .iter()
            .any(|material| material.experience == doc.id)
        {
            continue;
        }
        let row = tx.one(
            "SELECT q.event_id,q.version FROM analysis_queue q
             JOIN records r ON q.event_id=r.id AND q.version=r.version
             WHERE r.parent=$1 AND r.deleted=false AND q.attempts=-1
             ORDER BY r.occurred DESC LIMIT 1",
            &[key(doc.id)],
        )?;
        if let Some(row) = row {
            append(tx, &mut job, row.id("event_id")?, row.id("version")?)?;
        }
        if job.materials.len() == 3 {
            break;
        }
    }
    Ok(Some(job))
}

fn append(tx: &mut Connection, job: &mut Job, id: Id, expected: Id) -> Result<bool> {
    let Some(source) = store::fetch(tx, id)? else {
        return Ok(false);
    };
    let Fact::Observation(event) = source.fact else {
        return Ok(false);
    };
    if event.actor != Actor::User || event.coverage != Coverage::Full || source.version != expected
    {
        return Ok(false);
    }
    if job.materials.is_empty() {
        job.ambiguous = event.ambiguous;
    } else if event.ambiguous {
        return Ok(false);
    }
    let place = event.observed_in.as_ref().map(|e| e.id());
    if !job.materials.is_empty() && place != job.place {
        return Ok(false);
    }
    let Some(raw) = store::fetch(tx, original_id(id))? else {
        return Ok(false);
    };
    let Some(collection) = store::fetch(tx, episode_id(event.experience))? else {
        return Ok(false);
    };
    let (Fact::Original(original), Fact::Episode(episode)) = (raw.fact, collection.fact) else {
        return Ok(false);
    };
    if original.observation != id
        || original.experience != event.experience
        || !episode.sources.contains(&id)
    {
        return Ok(false);
    }
    let application =
        super::super::world::Catalog::load(tx, &original.text, event.observed_in.as_ref())?
            .application(&original.text, event.observed_in.as_ref(), true)
            .key();
    if job.application.as_ref().is_some_and(|s| s != &application) {
        return Ok(false);
    }
    job.application = Some(application);
    job.place = place;
    job.revisions.extend([
        (id, expected),
        (raw.id, raw.version),
        (collection.id, collection.version),
    ]);
    job.materials.push(Material {
        experience: event.experience,
        mentions: event.mentions,
        id,
        occurred_at: event.occurred_at.unwrap_or(event.seen_at),
        user: text::short(&original.text, 1400),
    });
    Ok(true)
}

fn current(tx: &mut Connection, job: &Job) -> Result<bool> {
    if store::settings(tx)?.version != job.settings {
        return Ok(false);
    }
    for &(id, version) in &job.revisions {
        if !store::fetch(tx, id)?.is_some_and(|doc| !doc.fact.deleted() && doc.version == version) {
            return Ok(false);
        }
    }
    Ok(true)
}

fn finish(tx: &mut Connection, job: Job, output: Option<Vec<Proposal>>) -> Result<()> {
    if !current(tx, &job)? {
        return Ok(());
    }
    let Some(proposals) = output else {
        let delay = 5000 * 4_i64.pow(job.attempts.clamp(0, 3) as u32);
        return tx.exec(
            "UPDATE analysis_queue SET attempts=attempts+1,next_at=$2 WHERE event_id=$1",
            &[key(job.event), Value::Int(now() + delay)],
        );
    };
    for proposal in proposals {
        match learning::apply(tx, None, proposal, now()) {
            Ok(_)
            | Err(
                Error::Rule(
                    RuleError::StaleRevision | RuleError::SourceUnavailable | RuleError::Invalid(_),
                )
                | Error::Missing
                | Error::Denied,
            ) => {}
            Err(err) => return Err(err),
        }
    }
    tx.exec(
        "UPDATE analysis_queue SET attempts=-1 WHERE event_id=$1",
        &[key(job.event)],
    )
}
