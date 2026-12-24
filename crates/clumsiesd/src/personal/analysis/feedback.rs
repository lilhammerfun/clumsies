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
    record::{Document, Fact},
    text,
};
use std::{sync::Arc, time::Duration};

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
            if self.background_judge() {
                return db.observe_with_review(input, access, None, true).await;
            }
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
        let Some(source) = db
            .read(move |tx| context(tx, &event, access))
            .await?
            .map(Arc::new)
        else {
            return Ok(None);
        };
        endpoint
            .judge_while(&source.exchange(&input.text), || {
                let expected = source.clone();
                let event = input.clone();
                db.read(move |tx| {
                    Ok(context(tx, &event, access)?.as_ref() == Some(expected.as_ref()))
                })
            })
            .await
            .map(Some)
    }
}

#[derive(PartialEq, Eq)]
pub(super) struct Context {
    settings: Id,
    action: Id,
    version: Id,
    goal: String,
    previous: String,
    outcome: Option<String>,
    expectation: Option<String>,
}

impl Context {
    pub(super) fn exchange<'a>(&'a self, reply: &'a str) -> Exchange<'a> {
        Exchange {
            settings: self.settings,
            action: self.action,
            version: self.version,
            goal: &self.goal,
            previous: &self.previous,
            outcome: self.outcome.as_deref(),
            expectation: self.expectation.as_deref(),
            reply,
        }
    }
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
    action_context(
        tx,
        settings.version,
        action,
        &input.source.host,
        input.occurred_at.unwrap_or_else(now),
    )
}

pub(super) fn action_context(
    tx: &mut Connection,
    settings: Id,
    action: Document,
    host: &str,
    cutoff: clumsies_memory::Timestamp,
) -> Result<Option<Context>> {
    let Fact::Observation(o) = action.fact else {
        return Ok(None);
    };
    if !o.actor.is_action()
        || o.source.host != host
        || o.coverage != clumsies_memory::experience::Coverage::Full
    {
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
        &[key(o.experience), hawdb::Value::Int(cutoff)],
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
        settings,
        action: action.id,
        version: action.version,
        goal: episode.goal,
        previous: text::short(&quote.text, 360),
        outcome,
        expectation,
    }))
}
