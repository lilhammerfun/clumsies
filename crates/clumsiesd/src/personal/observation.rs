//! Ingest an authorized upstream event once. Association, source material,
//! episodic summary, semantic changes and analysis jobs share one commit.
use super::store::{Fields, Statements, key};
use super::{
    Error, Result,
    analysis::{Pending, Services},
    learning, now,
    store::{self, Connection, Store},
};
use clumsies_bridge::{
    library::Receipt,
    session::{ImportStatus, PAGE_EVENTS},
};
use clumsies_memory::{
    Id, RuleError, Timestamp,
    experience::{
        Actor, Coverage, Episode, Experience, Observation, ObservationInput, Original, episode_id,
        original_id,
    },
    feedback::{self, Assessment, Feedback},
    record::{Document, Fact},
};
use hawdb::Value;

/// A bounded judgment from the authorized classifier. It is invalidated if
/// the owner changes permissions or the evaluated action has changed.
pub(super) struct Judgment {
    pub settings: Id,
    pub action: Id,
    pub version: Id,
    pub feedback: Vec<Feedback>,
    pub surprise: Option<u8>,
    pub consequence: Option<u8>,
}

#[derive(Clone, Copy, PartialEq, Eq)]
pub(super) enum SourceAccess {
    Import,
    Host,
}

impl Store {
    /// Hooks may be enabled halfway through a turn. Never create a conversation
    /// from the remaining tool calls, interrupt or final answer alone.
    pub async fn hook_follow_up(
        &self,
        mut input: ObservationInput,
        prompt: Option<Id>,
    ) -> Result<bool> {
        let at = now();
        input.validate(at)?;
        if !matches!(input.actor, Actor::Tool | Actor::Result | Actor::Assistant) {
            return Err(RuleError::InvalidTarget.into());
        }
        input.occurred_at = Some(at);
        self.write(move |tx| {
            let session = key(input.source.session_id());
            let row = match prompt {
                Some(id) => tx.one(
                    "SELECT parent FROM records WHERE id=$1 AND session_key=$2
                     AND kind='observation' AND actor='user' AND deleted=false",
                    &[key(id), session],
                )?,
                None => tx.one(
                    "SELECT parent FROM records WHERE session_key=$1 AND kind='observation'
                     AND actor='user' AND deleted=false AND occurred<=$2
                     ORDER BY occurred DESC,seq DESC LIMIT 1",
                    &[session, Value::Int(at)],
                )?,
            };
            let Some(row) = row else { return Ok(false) };
            input.experience = Some(row.id("parent")?);
            let (receipt, _) = ingest(tx, input, SourceAccess::Host, None, at)?;
            Ok(!receipt.duplicate)
        })
        .await
    }

    pub async fn observe(
        &self,
        input: ObservationInput,
        access: SourceAccess,
        judgment: Option<Judgment>,
    ) -> Result<Receipt> {
        self.observe_with_review(input, access, judgment, false)
            .await
    }

    pub(super) async fn observe_with_review(
        &self,
        mut input: ObservationInput,
        access: SourceAccess,
        judgment: Option<Judgment>,
        review: bool,
    ) -> Result<Receipt> {
        let at = now();
        input.validate(at)?;
        if access == SourceAccess::Host && input.occurred_at.is_none() {
            input.occurred_at = Some(at);
        }
        let (receipt, pending) = self
            .write(move |tx| ingest(tx, input, access, judgment, at))
            .await?;
        // Background feedback is limited to replies from connected hosts.
        // Import retries use this same path and must not replay earlier conversations.
        if review
            && access == SourceAccess::Host
            && let Some(job) = pending
        {
            self.reviews.enqueue(job);
        }
        Ok(receipt)
    }
}

/// Active SystemOne decisions need a committed preceding action. Without
/// that opt-in we can import a bounded page in a single HawDB transaction.
impl Services {
    pub async fn import(
        &self,
        db: &Store,
        page: Vec<ObservationInput>,
    ) -> Result<Vec<ImportStatus>> {
        if page.is_empty() || page.len() > PAGE_EVENTS {
            return Err(RuleError::Invalid("import batch").into());
        }
        if self.judge.is_none()
            || self.background_judge()
            || !db.settings().await?.values.external_analysis
        {
            let inputs = page.clone();
            let batch = db
                .write(move |tx| {
                    inputs
                        .into_iter()
                        .map(|input| {
                            let at = now();
                            input.validate(at)?;
                            ingest(tx, input, SourceAccess::Import, None, at)
                                .map(|(receipt, _)| import_status(receipt))
                        })
                        .collect::<Result<Vec<_>>>()
                })
                .await;
            match batch {
                Ok(result) => return Ok(result),
                Err(error) if recoverable(&error).is_some() => {}
                Err(error) => return Err(error),
            }
        }
        // Malformed or already erased sources roll back the fast path.
        // Retry individually to report the exact line and keep valid peers.
        let mut results = Vec::with_capacity(page.len());
        for input in page {
            let status = match self
                .observe(
                    db,
                    input,
                    SourceAccess::Import,
                    std::time::Duration::from_millis(120),
                )
                .await
            {
                Ok(receipt) => import_status(receipt),
                Err(error) => recoverable(&error).ok_or(error)?,
            };
            results.push(status);
        }
        Ok(results)
    }
}

fn import_status(receipt: Receipt) -> ImportStatus {
    if receipt.duplicate {
        ImportStatus::Duplicate
    } else {
        ImportStatus::Added
    }
}

fn recoverable(error: &Error) -> Option<ImportStatus> {
    match error {
        Error::Rule(RuleError::SourceUnavailable) => Some(ImportStatus::Unavailable),
        Error::Rule(RuleError::Invalid(_) | RuleError::InvalidTarget) | Error::Missing => {
            Some(ImportStatus::Invalid)
        }
        _ => None,
    }
}

fn ingest(
    tx: &mut Connection,
    input: ObservationInput,
    access: SourceAccess,
    judgment: Option<Judgment>,
    at: Timestamp,
) -> Result<(Receipt, Option<Pending>)> {
    let settings = store::settings(tx)?;
    let permissions = &settings.values;
    if !permissions.observe
        || (access == SourceAccess::Host && !permissions.allows(&input.source.host))
    {
        return Err(Error::Denied);
    }
    let id = input.source.id();
    if let Some(doc) = store::fetch(tx, id)? {
        let Fact::Observation(event) = doc.fact else {
            return Err(RuleError::SourceUnavailable.into());
        };
        if event.actor != input.actor || input.experience.is_some_and(|x| x != event.experience) {
            return Err(RuleError::Invalid("source identity was reused").into());
        }
        return Ok((receipt(&event, true, vec![]), None));
    }
    let prior = previous(tx, &input, at)?;
    let judgment =
        judgment.filter(|v| permissions.external_analysis && v.settings == settings.version);
    let mut event = associate(
        &input,
        prior.as_ref(),
        judgment,
        at,
        permissions.keep_originals,
    )?;
    let experience = load_experience(tx, &input, &event, at)?;
    if experience.first_event != id {
        // A user reviewing an episode must see new material before they
        // can confirm an irreversible operation on the whole episode.
        store::put(
            tx,
            &Document::new(event.experience, Fact::Experience(experience.clone()), at),
        )?;
    }
    bind_recall(tx, &mut event)?;
    let catalog = if !input.partial && input.actor == Actor::User {
        let catalog =
            super::world::Catalog::for_source(tx, &input.text, event.observed_in.as_ref(), id)?;
        if !super::identity::compares_identities(&input.text) {
            event.mentions = catalog.mentions(&input.text);
        }
        event.ambiguous = catalog.has_collision(&input.text);
        Some(catalog)
    } else {
        None
    };
    let source = Document::new(id, Fact::Observation(event.clone()), at);
    store::put(tx, &source)?;
    if permissions.keep_originals {
        let retained = Original {
            observation: id,
            experience: event.experience,
            text: input.text.clone(),
        };
        store::put(
            tx,
            &Document::new(original_id(id), Fact::Original(retained), at),
        )?;
    }
    update_episode(tx, &experience, &event, &input.text, at)?;
    let affected = match catalog {
        Some(catalog) => learning::from_message(tx, &event, &input.text, access, at, &catalog)?,
        None => Vec::new(),
    };
    let full_user = permissions.keep_originals && !input.partial && input.actor == Actor::User;
    let pending = if full_user
        && permissions.external_analysis
        && let Some(ref action) = prior
        && matches!(&action.fact, Fact::Observation(o) if o.actor.is_action() && o.source.host == event.source.host && o.coverage == Coverage::Full)
    {
        Some(Pending::new(&source, action, settings.version, access))
    } else {
        None
    };
    // Importing an old file is not consent to send its contents to the model.
    if full_user && access == SourceAccess::Host && settings.extraction.is_some_and(|g| g.enabled) {
        tx.exec(
            "INSERT INTO analysis_queue(event_id,version,priority,attempts,next_at)
             VALUES($1,$2,$3,0,$4)",
            &[
                key(id),
                key(source.version),
                Value::Float(event.significance().score().unwrap_or(0.0)),
                Value::Int(at),
            ],
        )?;
    }
    Ok((receipt(&event, false, affected), pending))
}

fn receipt(event: &Observation, duplicate: bool, affected: Vec<Id>) -> Receipt {
    Receipt {
        event: event.source.id(),
        experience: event.experience,
        duplicate,
        feedback: event.feedback.clone(),
        response: event.response(),
        affected,
    }
}

pub(super) fn previous(
    conn: &mut Connection,
    input: &ObservationInput,
    at: Timestamp,
) -> Result<Option<Document>> {
    if let Some(id) = input.response_to {
        let doc = store::get(conn, id)?;
        let Fact::Observation(target) = &doc.fact else {
            return Err(RuleError::InvalidTarget.into());
        };
        // A host may follow up in another session, but may not attach
        // an evaluation to an action owned by a different host.
        if target.source.host != input.source.host
            || (input.actor == Actor::User && !target.actor.is_action())
            || matches!((target.occurred_at,input.occurred_at),(Some(a),Some(b)) if a>b)
        {
            return Err(RuleError::InvalidTarget.into());
        }
        return Ok(Some(doc));
    }
    // Arrival time alone must not reassociate historical imports with a
    // later answer. Only the latest preceding event in this session qualifies.
    let row = conn.one(
        "SELECT * FROM records WHERE session_key=$1 AND kind='observation' AND deleted=false
        AND occurred<=$2 ORDER BY occurred DESC,seq DESC LIMIT 1",
        &[
            key(input.source.session_id()),
            Value::Int(input.occurred_at.unwrap_or(at)),
        ],
    )?;
    let Some(row) = row else {
        return Ok(None);
    };
    let doc = store::decode(&row)?;
    let Fact::Observation(o) = &doc.fact else {
        return Err(Error::Integrity);
    };
    if input.experience.is_some_and(|x| x != o.experience) {
        return Ok(None);
    }
    if input.actor == Actor::User
        && !o.actor.is_action()
        && let Some(action) = o.response_to
        && let Some(candidate) = store::fetch(conn, action)?
        && let Fact::Observation(prior) = &candidate.fact
        && prior.actor.is_action()
        && prior.experience == o.experience
        && prior.source.host == input.source.host
    {
        return Ok(Some(candidate));
    }
    Ok(Some(doc))
}

/// Keep explicit local attributions when a provider conflates clauses.
/// A conflict also invalidates aggregate scores for the whole message.
pub(super) fn apply_feedback(parts: &mut Vec<Feedback>, j: &Judgment) -> bool {
    let mut consistent = true;
    // Only replace an assessment for a span the judge actually handled.
    // An uncertain first clause must not hide a later, clear objection.
    for judged in &j.feedback {
        let overlaps =
            |local: &feedback::Feedback| local.start < judged.end && judged.start < local.end;
        // A single model fragment may cover several clauses. Preserve
        // explicit attribution when the model merges or reverses them.
        if parts.iter().filter(|local| overlaps(local)).any(|local| {
            local.assessment != Assessment::Unknown && local.assessment != judged.assessment
        }) {
            consistent = false;
            continue;
        }
        if judged.assessment == Assessment::Unknown && parts.iter().any(overlaps) {
            continue;
        }
        parts.retain(|local| !overlaps(local));
        parts.push(judged.clone());
    }
    parts.sort_by_key(|part| part.start);
    parts.truncate(64);
    consistent
}

fn associate(
    input: &ObservationInput,
    prior: Option<&Document>,
    judgment: Option<Judgment>,
    at: Timestamp,
    retain: bool,
) -> Result<Observation> {
    let preceding = prior.and_then(|d| match &d.fact {
        Fact::Observation(o) => Some(o),
        _ => None,
    });
    let action = preceding
        .filter(|o| o.actor.is_action())
        .map(|o| o.source.id());
    let mut parts = if input.actor == Actor::User {
        feedback::classify(&input.text, action)
    } else {
        vec![]
    };
    let assessed = judgment.filter(|j| {
        action == Some(j.action)
            && prior.is_some_and(|d| d.version == j.version)
            && !parts.iter().any(|p| {
                matches!(
                    p.assessment,
                    Assessment::Stop | Assessment::Correction | Assessment::ExecutionError
                )
            })
    });
    let assessed = assessed.filter(|j| apply_feedback(&mut parts, j));
    let continues = input.actor != Actor::User
        || input.response_to.is_some()
        || parts.iter().any(|f| f.action.is_some())
            && !parts.iter().any(|f| f.assessment == Assessment::NewGoal);
    let related = preceding.filter(|_| continues);
    if input
        .experience
        .zip(related)
        .is_some_and(|(x, o)| x != o.experience)
    {
        return Err(RuleError::InvalidTarget.into());
    }
    let experience = input
        .experience
        .or_else(|| related.map(|o| o.experience))
        .unwrap_or_else(|| input.source.experience_id());
    let coverage = if !retain {
        Coverage::NotCollected
    } else if input.partial {
        Coverage::Partial
    } else {
        Coverage::Full
    };
    Ok(Observation {
        experience,
        actor: input.actor,
        source: input.source.clone(),
        occurred_at: input.occurred_at,
        seen_at: at,
        observed_in: input.project.clone(),
        mentions: Vec::new(),
        ambiguous: false,
        response_to: input.response_to.or_else(|| related.map(|o| o.source.id())),
        recall_id: input.recall_id,
        coverage,
        feedback: parts,
        late_rejection: false,
        surprise: assessed.as_ref().and_then(|j| j.surprise),
        consequence: assessed.as_ref().and_then(|j| j.consequence),
    })
}

fn load_experience(
    conn: &mut Connection,
    input: &ObservationInput,
    event: &Observation,
    at: Timestamp,
) -> Result<Experience> {
    let id = event.experience;
    if let Some(doc) = store::fetch(conn, id)? {
        return match doc.fact {
            Fact::Experience(e) if e.host == input.source.host => Ok(e),
            Fact::Experience(_) => Err(RuleError::InvalidTarget.into()),
            _ => Err(RuleError::SourceUnavailable.into()),
        };
    }
    if input.experience.is_some() || id != input.source.experience_id() {
        return Err(Error::Missing);
    }
    let experience = Experience::from_event(input, input.occurred_at.unwrap_or(at));
    store::put(
        conn,
        &Document::new(id, Fact::Experience(experience.clone()), at),
    )?;
    Ok(experience)
}

fn bind_recall(conn: &mut Connection, event: &mut Observation) -> Result<()> {
    let session = event.source.session_id();
    if let Some(id) = event.recall_id {
        let row = conn
            .one(
                "SELECT experience FROM recalls WHERE id=$1 AND session_key=$2",
                &[key(id), key(session)],
            )?
            .ok_or(RuleError::InvalidTarget)?;
        if row
            .optional_id("experience")?
            .is_some_and(|e| e != event.experience)
        {
            return Err(RuleError::InvalidTarget.into());
        }
    } else if event.actor.is_action() {
        event.recall_id = conn
            .one(
                "SELECT id FROM recalls
             WHERE session_key=$1 AND experience=$2 AND recorded_at<=$3
             ORDER BY recorded_at DESC LIMIT 1",
                &[
                    key(session),
                    key(event.experience),
                    Value::Int(event.occurred_at.unwrap_or(event.seen_at)),
                ],
            )?
            .map(|row| row.id("id"))
            .transpose()?;
    }
    Ok(())
}

fn update_episode(
    conn: &mut Connection,
    experience: &Experience,
    event: &Observation,
    text: &str,
    at: Timestamp,
) -> Result<()> {
    let id = episode_id(event.experience);
    let mut summary = match store::fetch(conn, id)?.map(|d| d.fact) {
        Some(Fact::Episode(v)) => v,
        None => Episode::start(
            event.experience,
            &experience.goal,
            experience.started_at,
            event.significance(),
        ),
        Some(_) => return Ok(()),
    };
    summary.append(event, text);
    store::put(conn, &Document::new(id, Fact::Episode(summary), at))?;
    Ok(())
}
