//! Retrieval is driven by a single monotonic time origin. An idempotent
//! replay rechecks previous references but never searches additional memory.
mod capacity;
mod context;
mod journal;
mod run;
mod selection;
mod verify;

use super::{
    Error, Result,
    index::Index,
    now,
    store::{self, Store},
};
use clumsies_bridge::settings::Settings;
use clumsies_memory::{
    RuleError,
    feedback::{self, Response},
    recall::{Outcome, Record, Request, StopReason},
    stable_id,
};
use std::time::{Duration, Instant};

impl Store {
    /// Read-only counterfactual. Preserve the rejection's goal and all
    /// search cues but run the normal policy, without recording an offer.
    #[cfg(test)]
    pub(super) async fn normal_control(&self, index: &Index, req: Request) -> Result<Outcome> {
        let prefs = self.settings().await?.values;
        let input = req.clone();
        let budget = prefs.budget_ms;
        let started = Instant::now();
        let context::Start::Fresh(mut ctx) = self
            .read(move |conn| context::resolve(conn, &input, budget))
            .await?
        else {
            return Err(RuleError::InvalidTransition.into());
        };
        if ctx.record.response != Response::Expand {
            return Err(RuleError::InvalidTransition.into());
        }
        ctx.record.response = Response::Normal;
        ctx.record.allowance = budget.plan(Response::Normal, None);
        let (outcome, _) = run::Run::new(*ctx, req, prefs, started)
            .execute(self, index)
            .await?;
        Ok(outcome)
    }

    pub async fn recall(
        &self,
        index: &Index,
        req: Request,
        settings: Settings,
        started: Instant,
    ) -> Result<Outcome> {
        self.retrieve(index, req, settings, started, false).await
    }

    pub async fn prompt_recall(
        &self,
        index: &Index,
        req: Request,
        settings: Settings,
    ) -> Result<Outcome> {
        self.retrieve(index, req, settings, Instant::now(), true)
            .await
    }

    async fn retrieve(
        &self,
        index: &Index,
        req: Request,
        settings: Settings,
        started: Instant,
        for_prompt: bool,
    ) -> Result<Outcome> {
        req.validate()?;
        let prefs = &settings.values;
        if !prefs.allows(&req.host) || !prefs.recall {
            return Err(Error::Denied);
        }
        let budget = prefs.budget_ms;
        let end = started + Duration::from_millis(u64::from(budget.max_ms()));
        if Instant::now() >= end {
            return Ok(expired(&req, &settings, started));
        }
        let input = req.clone();
        let start = tokio::time::timeout_at(
            end.into(),
            self.read(move |conn| context::resolve(conn, &input, budget)),
        )
        .await;
        let start = match start {
            Ok(value) => value?,
            Err(_) => return Ok(expired(&req, &settings, started)),
        };
        match start {
            context::Start::Resume(record) => {
                let record = *record;
                let source = req.clone();
                let quotes = prefs.quote_originals && req.wants_original();
                let expected = settings.version;
                let future = self.read(move |conn| {
                    if store::settings(conn)?.version != expected {
                        return Err(RuleError::StaleRevision.into());
                    }
                    let mut hits = Vec::new();
                    let mut missing = Vec::new();
                    let event = clumsies_memory::experience::Source {
                        host: source.host.clone(),
                        session: source.session.clone(),
                        event: source.request_id.clone(),
                    };
                    let observed = match store::fetch(conn, event.id())?.map(|d| d.fact) {
                        Some(clumsies_memory::record::Fact::Observation(o)) => o.observed_in,
                        _ => None,
                    };
                    let place = source.project.as_ref().or(observed.as_ref());
                    let mut focus = super::world::Catalog::load(conn, &source.query, place)?
                        .focus(&source.query, place);
                    let scope = verify::Scope {
                        focus: Some(&focus),
                        as_of: source.as_of,
                        known_at: source.known_at,
                        goal: &source.query,
                        experience: record.experience,
                        history: source.wants_history(),
                        quotes,
                        target: source.target,
                    };
                    for reference in &record.offered {
                        if Instant::now() >= end {
                            break;
                        }
                        if let Some(hit) = verify::replay(conn, &scope, *reference)? {
                            hits.push(hit);
                        }
                    }
                    if focus.indirect
                        && hits.len() < record.offered.len()
                        && (!source.wants_history() || source.has_snapshot())
                    {
                        selection::follow(conn, &mut focus, &hits, end)?;
                        let scope = verify::Scope {
                            focus: Some(&focus),
                            as_of: source.as_of,
                            known_at: source.known_at,
                            goal: &source.query,
                            experience: record.experience,
                            history: source.wants_history(),
                            quotes,
                            target: source.target,
                        };
                        for reference in &record.offered {
                            if Instant::now() >= end {
                                break;
                            }
                            if !hits.iter().any(|h| h.reference == *reference)
                                && let Some(hit) = verify::replay(conn, &scope, *reference)?
                            {
                                hits.push(hit);
                            }
                        }
                        hits.sort_by_key(|h| record.offered.iter().position(|v| v == &h.reference));
                    }
                    if hits.len() < record.offered.len() {
                        missing.push("部分内容已变更或在本机不可用。".to_owned());
                    }
                    // A retry may have originated from a tool lookup, or
                    // predate the current host context limit.
                    if for_prompt && clumsies_bridge::hosts::prompt::fit(&mut hits) {
                        missing.push("部分内容超出对话长度限制，未提供。".into());
                    }
                    Ok(Outcome {
                        record,
                        hits,
                        missing,
                    })
                });
                tokio::time::timeout_at(end.into(), future)
                    .await
                    .unwrap_or_else(|_| Ok(expired(&req, &settings, started)))
            }
            context::Start::Fresh(ctx) => {
                let run = run::Run::new(*ctx, req, settings.values, started);
                let (mut outcome, hash) = run.execute(self, index).await?;
                if for_prompt && clumsies_bridge::hosts::prompt::fit(&mut outcome.hits) {
                    outcome
                        .missing
                        .push("部分内容超出对话长度限制，未提供。".into());
                }
                journal::finish(self, settings.version, hash, outcome).await
            }
        }
    }
}

fn expired(req: &Request, settings: &Settings, started: Instant) -> Outcome {
    let response = feedback::response(&feedback::classify(&req.query, None), None);
    let reason = StopReason::skipped(response).unwrap_or(StopReason::Deadline);
    let record = Record {
        id: context::recall_key(req),
        session: stable_id("session", &[&req.host, &req.session]),
        experience: req.goal,
        feedback: None,
        action: None,
        response,
        previous: None,
        allowance: settings.values.budget_ms.plan(Response::Normal, None),
        elapsed_us: started.elapsed().as_micros() as u64,
        stages: vec![],
        examined: vec![],
        offered: vec![],
        used: None,
        reason,
        at: now(),
    };
    Outcome {
        record,
        hits: vec![],
        missing: vec!["检索时间不足，未提供未经核对的内容。".into()],
    }
}
