//! Priority-based extraction from authorized, retained evidence. Queue entries
//! contain only keys. A completed entry may provide independent corroboration
//! until permissions change or the underlying event is removed.

use super::{Material, Services};
use crate::personal::{
    Error, Result, learning, now,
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

struct Job {
    event: Id,
    settings: Id,
    attempts: i64,
    revisions: Vec<(Id, Id)>,
    materials: Vec<Material>,
}

impl Services {
    /// One worker per active profile. No database handle survives model I/O.
    pub async fn extract_next(&self, db: &Store) -> Result<bool> {
        let Some(endpoint) = &self.extractor else {
            return Ok(false);
        };
        let Some(job) = db.write(select).await? else {
            return Ok(false);
        };
        let response = endpoint.extract(&job.materials).await;
        let failure = response.as_ref().err().map(|e| e.problem().code);
        db.write(move |tx| finish(tx, job, response.ok())).await?;
        if let Some(code) = failure {
            tracing::warn!(%code,"memory extraction deferred");
        }
        Ok(true)
    }
}

fn select(tx: &mut Connection) -> Result<Option<Job>> {
    let settings = store::settings(tx)?;
    if !settings.values.observe
        || !settings.values.external_analysis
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
        revisions: Vec::new(),
    };
    let Some(experience) = append(tx, &mut job, event, row.id("version")?)? else {
        tx.exec(
            "DELETE FROM analysis_queue WHERE event_id=$1",
            &[key(event)],
        )?;
        return Ok(None);
    };
    // Retrieve only other authorized episodes with content-related cues. No
    // unrelated transcript or entire personal library is sent for comparison.
    let query = job.materials.first().ok_or(Error::Integrity)?.user.clone();
    for candidate in store::keywords(tx, &query, 12)? {
        let Some(doc) = store::fetch(tx, candidate)? else {
            continue;
        };
        let Fact::Experience(_) = doc.fact else {
            continue;
        };
        if doc.id == experience {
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

fn append(tx: &mut Connection, job: &mut Job, id: Id, expected: Id) -> Result<Option<Id>> {
    let Some(source) = store::fetch(tx, id)? else {
        return Ok(None);
    };
    let Fact::Observation(event) = source.fact else {
        return Ok(None);
    };
    if event.actor != Actor::User || event.coverage != Coverage::Full || source.version != expected
    {
        return Ok(None);
    }
    let Some(raw) = store::fetch(tx, original_id(id))? else {
        return Ok(None);
    };
    let Some(collection) = store::fetch(tx, episode_id(event.experience))? else {
        return Ok(None);
    };
    let (Fact::Original(original), Fact::Episode(episode)) = (raw.fact, collection.fact) else {
        return Ok(None);
    };
    if original.observation != id
        || original.experience != event.experience
        || !episode.sources.contains(&id)
    {
        return Ok(None);
    }
    job.revisions.extend([
        (id, expected),
        (raw.id, raw.version),
        (collection.id, collection.version),
    ]);
    job.materials.push(Material {
        id,
        goal: episode.goal,
        user: text::short(&original.text, 1400),
        action: episode.action,
        outcome: episode.outcome,
    });
    Ok(Some(event.experience))
}

fn finish(tx: &mut Connection, job: Job, output: Option<Vec<Proposal>>) -> Result<()> {
    if store::settings(tx)?.version != job.settings {
        return Ok(());
    }
    for (id, version) in job.revisions {
        if !store::fetch(tx, id)?.is_some_and(|doc| !doc.fact.deleted() && doc.version == version) {
            // A new observation may have extended the episode. Re-select live
            // evidence on the next pass, never apply the stale model answer.
            return Ok(());
        }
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
