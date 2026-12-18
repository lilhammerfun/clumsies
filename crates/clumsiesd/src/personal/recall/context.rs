//! Resolve the target and the *prior* retrieval. An unanswered objection
//! may refer back to the same action but can never start another escalation.
use super::{
    Error, Result,
    store::{self, Connection},
};
use crate::personal::{
    now, observation,
    world::{Catalog, Focus},
};
use clumsies_memory::{
    Id, RuleError,
    experience::{Actor, ObservationInput, Source, episode_id},
    feedback::{self, Response},
    recall::{Budget, Record, Request, StopReason},
    record::{Document, Fact},
    stable_id, text,
};
use sha2::{Digest, Sha256};

use store::{Fields, Statements, key, optional};
#[derive(Clone)]
pub(super) struct Context {
    pub record: Record,
    pub focus: Focus,
    pub prior: Option<Record>,
    pub goal: String,
    pub cues: String,
    pub previous_sources: Vec<Id>,
    pub exclude_current: Option<Id>,
    pub fingerprint: Vec<u8>,
}

pub(super) enum Start {
    Resume(Box<Record>),
    Fresh(Box<Context>),
}

fn source(req: &Request) -> Source {
    Source {
        host: req.host.clone(),
        session: req.session.clone(),
        event: req.request_id.clone(),
    }
}

pub(super) fn recall_key(req: &Request) -> Id {
    stable_id("recall", &[&req.host, &req.session, &req.request_id])
}
pub(super) fn fingerprint(req: &Request) -> Result<Vec<u8>> {
    Ok(Sha256::digest(serde_json::to_vec(req)?).to_vec())
}

pub(super) fn resolve(conn: &mut Connection, req: &Request, budget: Budget) -> Result<Start> {
    let src = source(req);
    let session = src.session_id();
    let id = recall_key(req);
    let fingerprint = fingerprint(req)?;
    if let Some(row) = conn.one(
        "SELECT fingerprint,content FROM recalls WHERE id=$1",
        &[key(id)],
    )? {
        if row.bytes("fingerprint")? != fingerprint {
            return Err(RuleError::Invalid("request identity was reused").into());
        }
        return Ok(Start::Resume(serde_json::from_slice(
            row.bytes("content")?,
        )?));
    }
    let observed = store::fetch(conn, src.id())?;
    let user = match observed.as_ref().map(|d| &d.fact) {
        Some(Fact::Observation(o)) if o.actor == Actor::User => Some(o),
        Some(Fact::Tombstone { .. }) => return Err(RuleError::SourceUnavailable.into()),
        _ => None,
    };
    let mut experience = req.goal.or_else(|| user.map(|v| v.experience));
    if experience
        .zip(user)
        .is_some_and(|(id, o)| id != o.experience)
    {
        return Err(RuleError::InvalidTarget.into());
    }
    if let (Some(id), Some(observed)) = (req.response_to, user)
        && observed.response_to != Some(id)
    {
        return Err(RuleError::InvalidTarget.into());
    }
    let reference = req.response_to.or_else(|| user.and_then(|o| o.response_to));
    let previous = if let Some(action) = reference {
        Some(store::get(conn, action)?)
    } else if user.is_none() {
        let input = ObservationInput {
            project: None,
            source: src.clone(),
            actor: Actor::User,
            text: String::new(),
            occurred_at: None,
            response_to: None,
            experience,
            recall_id: None,
            partial: false,
        };
        observation::previous(conn, &input, now())?
    } else {
        None
    };
    let preceding = match previous.as_ref().map(|d| &d.fact) {
        Some(Fact::Observation(action))
            if action.actor.is_action() && action.source.host == req.host =>
        {
            Some(action)
        }
        _ if reference.is_some() => return Err(RuleError::InvalidTarget.into()),
        _ => None,
    };
    let action_id = preceding.map(|a| a.source.id());
    let parts = user
        .map(|o| o.feedback.clone())
        .unwrap_or_else(|| feedback::classify(&req.query, action_id));
    let mut mode = user.map_or_else(|| feedback::response(&parts, action_id), |o| o.response());
    let follows = reference.is_some() || parts.iter().any(|f| f.action.is_some());
    let action = action_id.filter(|_| follows);
    if follows && let Some(a) = preceding {
        if experience.is_some_and(|x| x != a.experience) {
            return Err(RuleError::InvalidTarget.into());
        }
        experience = Some(a.experience);
    }
    let mut previous_goal = None;
    let mut exclude_current = None;
    if let Some(x) = experience {
        let Fact::Experience(e) = store::get(conn, x)?.fact else {
            return Err(RuleError::InvalidTarget.into());
        };
        if e.host != req.host || (e.session != session && user.is_none() && reference.is_none()) {
            return Err(Error::Denied);
        }
        if e.first_event == src.id() {
            exclude_current = Some(episode_id(x));
        } else if follows || req.goal.is_some() {
            previous_goal = Some(e.goal);
        }
    }
    if mode == Response::Expand {
        if let Some(row) = conn.one(
            "SELECT content FROM recalls WHERE action_id=$1 AND expanded=true LIMIT 1",
            &[optional(action)],
        )? {
            let previous: Record = serde_json::from_slice(row.bytes("content")?)?;
            if previous.session == session {
                return Ok(Start::Resume(Box::new(previous)));
            }
            mode = Response::Normal;
        }
        if previous_goal.is_none() {
            mode = Response::Normal;
        }
    }
    let prior = if follows {
        match preceding.and_then(|a| a.recall_id) {
            Some(id) => super::journal::load(conn, id)?,
            None => None,
        }
    } else {
        None
    };
    let prior = prior.filter(|r| r.experience == experience);
    let previous_sources: Vec<_> = prior
        .iter()
        .flat_map(|p| p.offered.iter().map(|v| v.id))
        .collect();
    let mut cues = text::short(&req.query, 512);
    let goal = if let Some(ref goal) = previous_goal {
        format!("{goal}\n{cues}")
    } else {
        cues.clone()
    };
    if mode == Response::Expand || req.wants_history() {
        cues.clone_from(&goal);
        if let Some(experience) = experience
            && let Some(Document {
                fact: Fact::Episode(summary),
                ..
            }) = store::fetch(conn, episode_id(experience))?
            && let Some(action) = summary.action
        {
            cues.push('\n');
            cues.push_str(&action);
        }
    }
    let place = req
        .project
        .as_ref()
        .or_else(|| user.and_then(|o| o.observed_in.as_ref()))
        .or_else(|| {
            preceding
                .filter(|_| follows)
                .and_then(|o| o.observed_in.as_ref())
        });
    let catalog = Catalog::load(conn, &goal, place)?;
    let mut focus = catalog.focus(&req.query, place);
    if follows
        && !focus.explicit
        && !focus.indirect
        && !focus.ambiguous
        && focus.mentioned.is_empty()
        && focus.illustrations.is_empty()
        && let Some(earlier) = previous_goal.as_ref()
    {
        let prior_focus = catalog.focus(earlier, place);
        if prior_focus.explicit {
            focus = prior_focus;
        }
    }
    let allowance = budget.plan(mode, prior.as_ref().map(|p| p.allowance.allowance_ms));
    let record = Record {
        id,
        session,
        experience,
        feedback: user.filter(|o| !o.feedback.is_empty()).map(|_| src.id()),
        action,
        response: mode,
        previous: prior.as_ref().map(|r| r.id),
        allowance,
        elapsed_us: 0,
        stages: Vec::new(),
        examined: Vec::new(),
        offered: Vec::new(),
        used: None,
        reason: StopReason::NoMatch,
        at: now(),
    };
    Ok(Start::Fresh(Box::new(Context {
        record,
        focus,
        prior,
        goal,
        cues,
        previous_sources,
        exclude_current,
        fingerprint,
    })))
}
