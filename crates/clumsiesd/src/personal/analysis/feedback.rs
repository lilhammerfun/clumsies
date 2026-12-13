//! The classifier gets one bounded chance to help associate a user reply.
//! Clear local stop/correction instructions skip the network unconditionally.

use super::{Exchange, Services};
use crate::personal::{
    Result, now,
    observation::{self, Judgment, SourceAccess},
    store::{self, Connection, Fields, Statements, Store, key},
};
use clumsies_bridge::library::Receipt;
use clumsies_memory::{
    Id,
    experience::{Actor, ObservationInput, episode_id, original_id},
    feedback::{self, Assessment},
    record::Fact,
    text,
};
use std::time::Duration;

impl Services {
    pub async fn observe(
        &self,
        db: &Store,
        input: ObservationInput,
        access: SourceAccess,
        timeout: Duration,
    ) -> Result<Receipt> {
        input.validate(now())?;
        let judgment = if input.actor == Actor::User
            && !input.partial
            && self.judge.is_some()
            && !timeout.is_zero()
            && !feedback::classify(&input.text, None).iter().any(|v| {
                matches!(
                    v.assessment,
                    Assessment::Stop | Assessment::Correction | Assessment::ExecutionError
                )
            }) {
            // A transport fault must not prevent local observation.
            match tokio::time::timeout(timeout, self.classify(db, &input, access)).await {
                Ok(Ok(value)) => value,
                Ok(Err(error)) => {
                    tracing::debug!(code=%error.problem().code, "using local feedback rules");
                    None
                }
                Err(_) => None,
            }
        } else {
            None
        };
        db.observe(input, access, judgment).await
    }

    async fn classify(
        &self,
        db: &Store,
        input: &ObservationInput,
        access: SourceAccess,
    ) -> Result<Option<Judgment>> {
        let Some(endpoint) = &self.judge else {
            return Ok(None);
        };
        let event = input.clone();
        let Some(source) = db.read(move |tx| context(tx, &event, access)).await? else {
            return Ok(None);
        };
        endpoint
            .judge(&Exchange {
                settings: source.settings,
                action: source.action,
                version: source.version,
                goal: &source.goal,
                previous: &source.previous,
                outcome: source.outcome.as_deref(),
                expectation: source.expectation.as_deref(),
                reply: &input.text,
            })
            .await
            .map(Some)
    }
}

struct Context {
    settings: Id,
    action: Id,
    version: Id,
    goal: String,
    previous: String,
    outcome: Option<String>,
    expectation: Option<String>,
}

fn context(
    tx: &mut Connection,
    input: &ObservationInput,
    access: SourceAccess,
) -> Result<Option<Context>> {
    let settings = store::settings(tx)?;
    if !settings.values.observe
        || !settings.values.external_analysis
        || !settings.values.keep_originals
        || (access == SourceAccess::Host && !settings.values.allows(&input.source.host))
        || store::fetch(tx, input.source.id())?.is_some()
    {
        return Ok(None);
    }
    let Some(action) = observation::previous(tx, input, now())? else {
        return Ok(None);
    };
    let Fact::Observation(o) = action.fact else {
        return Ok(None);
    };
    if !o.actor.is_action() || o.source.host != input.source.host {
        return Ok(None);
    }
    let Fact::Episode(episode) = store::get(tx, episode_id(o.experience))?.fact else {
        return Ok(None);
    };
    let Fact::Original(quote) = store::get(tx, original_id(action.id))?.fact else {
        return Ok(None);
    };
    if quote.observation != action.id || quote.experience != o.experience {
        return Ok(None);
    }
    let mut expectation = None;
    let mut outcome = None;
    let at = o.occurred_at.unwrap_or(o.seen_at);
    let rows = tx.rows(
        "SELECT id,actor,occurred FROM records
         WHERE parent=$1 AND kind='observation' AND deleted=false
         AND actor IN ('expectation','result') AND occurred<=$2
         ORDER BY occurred DESC,seq DESC LIMIT 8",
        &[
            key(o.experience),
            hawdb::Value::Int(input.occurred_at.unwrap_or_else(now)),
        ],
    )?;
    for row in rows {
        let observed = row.int("occurred")?;
        let dest = match row.text("actor")? {
            "result" if observed >= at && outcome.is_none() => &mut outcome,
            "expectation" if observed <= at && expectation.is_none() => &mut expectation,
            _ => continue,
        };
        if let Some(doc) = store::fetch(tx, original_id(row.id("id")?))?
            && let Fact::Original(v) = doc.fact
        {
            *dest = Some(text::short(&v.text, 240));
        }
    }
    Ok(Some(Context {
        settings: settings.version,
        action: action.id,
        version: action.version,
        goal: episode.goal,
        previous: text::short(&quote.text, 360),
        outcome,
        expectation,
    }))
}
