//! Resolve proposals to observations inside the active library. This is the
//! only entry for learned semantic assertions, including model suggestions.
use super::{
    Error, Result, now,
    observation::SourceAccess,
    store::{self, Connection, Store},
};
use clumsies_bridge::api::Proposal;
use clumsies_memory::{
    Id, RuleError, Timestamp,
    experience::{Actor, Observation},
    formation,
    knowledge::{Change, Evidence, Knowledge, Meaning, Origin, Relation, Validity},
    record::{Document, Fact},
};

pub(super) fn from_message(
    conn: &mut Connection,
    event: &Observation,
    input: &str,
    access: SourceAccess,
    at: Timestamp,
) -> Result<Vec<Id>> {
    if event.actor != Actor::User {
        return Ok(vec![]);
    }
    if let Some(cue) = formation::withdrawal(input) {
        return Ok(withdraw(conn, &cue, event, at)?.into_iter().collect());
    }
    let mut changed = Vec::new();
    let occurred = event.occurred_at.unwrap_or(at);
    for suggestion in formation::from_user(input) {
        let id = suggestion.meaning.key();
        let incompatible = formation::incompatible(&suggestion.meaning);
        let mut replacements = Vec::new();
        let mut blocked = false;
        for other in incompatible {
            if let Some(Document {
                fact: Fact::Knowledge(k),
                ..
            }) = store::fetch(conn, other)?
                && k.current().validity != Validity::Revoked
                && formation::incompatible(&k.current().meaning).contains(&id)
            {
                // A guess or a timestamp-free import cannot undo a known
                // instruction, and an earlier utterance cannot win by arriving late.
                if suggestion.origin != Origin::Explicit
                    || !event.occurred_at.is_some_and(|t| t >= k.current().at)
                {
                    blocked = true;
                    break;
                }
                replacements.push((other, k));
            }
        }
        if blocked {
            continue;
        }
        let evidence = Evidence {
            experience: event.experience,
            observation: event.source.id(),
            relation: Relation::Supports,
            qualification: None,
        };
        let k = match store::fetch(conn, id)?.map(|d| d.fact) {
            None => Knowledge::propose(
                suggestion.meaning,
                suggestion.origin,
                evidence,
                occurred,
                event.significance(),
            )?,
            Some(Fact::Knowledge(mut k))
                if k.accepts_repetition(&suggestion.meaning, suggestion.origin) =>
            {
                let applied = match (suggestion.origin, k.current().validity) {
                    (Origin::Explicit, Validity::Revoked) => {
                        access == SourceAccess::Host
                            && k.restate(evidence, occurred, at, event.significance())
                    }
                    (Origin::Explicit, _) => k.declare(evidence, at, event.significance()),
                    _ => k.observe(evidence, at, event.significance()),
                };
                if !applied {
                    continue;
                }
                k
            }
            // A deleted, corrected or independently scoped interpretation
            // cannot be recreated by re-reading a transcript.
            _ => continue,
        };
        if k.current().validity == Validity::Revoked {
            continue;
        }
        for (other, previous) in replacements {
            revoke(conn, other, previous, event, at, "本人改变了要求")?;
            changed.push(other);
        }
        store::put(conn, &Document::new(id, Fact::Knowledge(k), at))?;
        changed.push(id);
    }
    Ok(changed)
}

fn withdraw(
    conn: &mut Connection,
    cue: &str,
    event: &Observation,
    at: Timestamp,
) -> Result<Option<Id>> {
    // The person can identify the old rule by its exact wording, or a
    // sufficiently specific substring that only one assertion contains.
    let mut ids = store::keywords(conn, cue, 65)?;
    // Search canonical text as well as the source utterance. The source may
    // already have been released or may be stored only on another device.
    for interpretation in formation::from_user(cue) {
        for id in store::keywords(conn, &interpretation.meaning.statement, 65)? {
            if !ids.contains(&id) {
                ids.push(id);
            }
        }
    }
    if ids.len() > 64 {
        return Ok(None);
    }
    let mut target = None;
    for id in ids {
        let doc = store::get(conn, id)?;
        let Fact::Knowledge(k) = doc.fact else {
            continue;
        };
        if k.current().validity == Validity::Revoked {
            continue;
        }
        let r = k.current();
        if formation::names_requirement(cue, &r.meaning)
            && event.occurred_at.is_some_and(|when| when >= r.at)
        {
            if target.is_some() {
                return Ok(None);
            }
            target = Some((doc.id, k));
        }
    }
    let Some((id, k)) = target else {
        return Ok(None);
    };
    revoke(conn, id, k, event, at, "本人撤销")?;
    Ok(Some(id))
}

fn revoke(
    conn: &mut Connection,
    id: Id,
    mut k: Knowledge,
    event: &Observation,
    at: Timestamp,
    reason: &str,
) -> Result<()> {
    k.observe(
        Evidence {
            experience: event.experience,
            observation: event.source.id(),
            relation: Relation::Qualifies,
            qualification: Some(reason.into()),
        },
        at,
        event.significance(),
    );
    k.change(k.current().id, Change::Revoke, at)?;
    store::put(conn, &Document::new(id, Fact::Knowledge(k), at))?;
    Ok(())
}

impl Store {
    pub async fn learn(&self, host: &str, proposal: Proposal) -> Result<Id> {
        let host = host.to_owned();
        self.write(move |tx| {
            let settings = store::settings(tx)?;
            if !settings.values.observe || !settings.values.allows(&host) {
                return Err(Error::Denied);
            }
            apply(tx, Some(&host), proposal, now())
        })
        .await
    }
}

pub(super) fn apply(
    conn: &mut Connection,
    host: Option<&str>,
    proposal: Proposal,
    at: Timestamp,
) -> Result<Id> {
    let Proposal {
        sources,
        meaning,
        principle,
        relation,
        qualification,
        existing,
        version,
    } = proposal;
    meaning.validate()?;
    if sources.is_empty()
        || sources.len() > 32
        || existing.is_some() != version.is_some()
        || (relation != Relation::Supports && existing.is_none())
        || (principle
            && (meaning.rationale.trim().is_empty()
                || meaning.conditions.is_empty()
                || meaning.exceptions.is_empty()))
    {
        return Err(RuleError::Invalid("proposal references or conditions").into());
    }
    let id = existing.unwrap_or_else(|| meaning.key());
    let mut k = match store::fetch(conn, id)? {
        None if existing.is_none() => None,
        None => return Err(Error::Missing),
        Some(doc) => {
            let Fact::Knowledge(value) = doc.fact else {
                return Err(RuleError::SourceUnavailable.into());
            };
            if version.is_some_and(|v| v != doc.version)
                || value.current().meaning != meaning
                || value.current().validity == Validity::Revoked
                || value.current().origin == Origin::Corrected
                || (value.current().origin == Origin::Explicit
                    && (existing.is_none() || relation != Relation::Qualifies))
            {
                return Err(RuleError::StaleRevision.into());
            }
            Some(value)
        }
    };
    let mut changed = false;
    for source in sources {
        let Fact::Observation(o) = store::get(conn, source)?.fact else {
            return Err(RuleError::InvalidTarget.into());
        };
        if host.is_some_and(|name| name != o.source.host)
            || !matches!(store::get(conn, o.experience)?.fact, Fact::Experience(_))
            || (!principle && relation == Relation::Supports && o.actor != Actor::User)
        {
            return Err(Error::Denied);
        }
        let evidence = Evidence {
            experience: o.experience,
            observation: source,
            relation,
            qualification: qualification.clone(),
        };
        if let Some(k) = k.as_mut() {
            changed |= k.observe(evidence, at, o.significance());
        } else {
            let origin = if principle {
                Origin::Principle
            } else {
                Origin::Inferred
            };
            k = Some(Knowledge::propose(
                meaning.clone(),
                origin,
                evidence,
                at,
                o.significance(),
            )?);
            changed = true;
        }
    }
    if changed {
        store::put(
            conn,
            &Document::new(id, Fact::Knowledge(k.ok_or(RuleError::InvalidTarget)?), at),
        )?;
    }
    Ok(id)
}

/// Narrow the situation and update its machine-readable applicability at
/// the same time. A client may send explicit groups for nonliteral cues.
pub(super) fn constrain(meaning: &mut Meaning, prior: &Meaning) {
    if meaning.scope != prior.scope
        && (meaning.conditions == prior.conditions || meaning.conditions.is_empty())
    {
        let new_scope = meaning.scope.clone();
        meaning.constrain(&new_scope);
    }
}
