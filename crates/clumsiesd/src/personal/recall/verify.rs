//! The graph returns hints. Only a current, authorized document can supply
//! text. A historical description has no authority over the current task.
use super::{
    Result,
    store::{self, Connection},
};
use clumsies_memory::{
    Id,
    experience::{Actor, Coverage, episode_id, original_id},
    knowledge::{Origin, Validity},
    recall::{Hit, Reference, Representation},
    record::{Document, Fact},
    text,
};
use std::collections::BTreeSet;
use store::{Fields, Statements, key};

pub(super) struct Scope<'a> {
    pub goal: &'a str,
    pub experience: Option<Id>,
    pub history: bool,
    pub quotes: bool,
    pub target: Option<Id>,
}

pub(super) struct Verified {
    pub hit: Hit,
    pub searchable: String,
    pub strength: f64,
    pub confidence: f64,
    pub priority: bool,
    /// A conditional match or a standing instruction on how to answer.
    /// Personal facts without a relevant cue stay out of unrelated prompts.
    pub directly_applicable: bool,
}

pub(super) fn candidate(
    conn: &mut Connection,
    scope: &Scope<'_>,
    id: Id,
    version: Option<Id>,
) -> Result<Option<Verified>> {
    let Some(mut doc) = store::fetch(conn, id)? else {
        return Ok(None);
    };
    if version.is_some_and(|v| v != doc.version) || doc.fact.deleted() {
        return Ok(None);
    }
    let key = match &doc.fact {
        Fact::Experience(_) => Some(episode_id(doc.id)),
        Fact::Observation(o) => Some(episode_id(o.experience)),
        Fact::Original(_) | Fact::Tombstone { .. } => return Ok(None),
        _ => None,
    };
    if let Some(key) = key {
        let Some(summary) = store::fetch(conn, key)? else {
            return Ok(None);
        };
        doc = summary;
    }
    verify(conn, scope, &doc)
}

fn verify(conn: &mut Connection, scope: &Scope<'_>, doc: &Document) -> Result<Option<Verified>> {
    let mut hit = Hit {
        reference: Reference {
            id: doc.id,
            revision: doc.version,
            form: Representation::Episode,
        },
        text: String::new(),
        origin: None,
        validity: None,
        scope: None,
        conditions: Vec::new(),
        only_here: false,
        exceptions: vec![],
        sources: vec![],
        historical: scope.history,
        verbatim: false,
        actor: None,
        partial: false,
    };
    let now = crate::personal::now();
    let mut directly_applicable = false;
    let (strength, confidence, priority) = match &doc.fact {
        Fact::Knowledge(k) => {
            let r = k.current();
            if r.validity == Validity::Revoked
                || (!scope.history && !k.applies_in(scope.goal, scope.experience))
            {
                return Ok(None);
            }
            // A partially replicated claim cannot act as a fully verified
            // preference while its underlying observations are still missing.
            let mut supported = BTreeSet::new();
            for evidence in &r.evidence {
                if evidence.relation != clumsies_memory::knowledge::Relation::Supports {
                    continue;
                }
                let observation = conn.one(
                    "SELECT parent FROM records WHERE id=$1 AND kind='observation' AND deleted=false",
                    &[key(evidence.observation)],
                )?;
                let Some(row) = observation else { continue };
                if row.optional_id("parent")? != Some(evidence.experience) {
                    continue;
                }
                let experience = conn.one(
                    "SELECT id FROM records WHERE id=$1 AND kind='experience' AND deleted=false",
                    &[key(evidence.experience)],
                )?;
                if experience.is_some() {
                    supported.insert(evidence.experience);
                    if supported.len() >= 2 {
                        break;
                    }
                }
            }
            let support = supported.len();
            let required = match r.origin {
                Origin::Corrected => 0,
                Origin::Explicit => 1,
                _ if scope.history => 1,
                _ => 2,
            };
            if support < required {
                return Ok(None);
            }
            let m = &r.meaning;
            directly_applicable = !m.conditions.is_empty()
                || m.only_here
                || (m.scope == "通用" && matches!(m.topic.as_str(), "表达方式" | "工作习惯"));
            hit.reference.form = Representation::Knowledge;
            hit.origin = Some(r.origin);
            hit.validity = Some(r.validity);
            hit.scope = Some(m.scope.clone());
            hit.conditions = m.conditions.clone();
            hit.only_here = m.only_here;
            hit.exceptions = m.exceptions.clone();
            hit.sources = r.evidence.iter().take(12).map(|e| e.observation).collect();
            hit.text = if scope.history || m.statement == m.guidance {
                m.statement.clone()
            } else {
                format!("{}\n{}", m.statement, m.guidance)
            };
            if !m.rationale.is_empty() {
                hit.text.push('\n');
                hit.text.push_str(&m.rationale);
            }
            let priority = r.origin.is_explicit() && r.validity == Validity::Active;
            (
                if priority {
                    1.
                } else {
                    k.retention().remaining(now)
                },
                r.confidence,
                priority,
            )
        }
        Fact::Episode(e) => {
            if !scope.history && Some(e.experience) == scope.experience {
                return Ok(None);
            }
            if conn
                .one(
                    "SELECT id FROM records WHERE id=$1 AND deleted=false AND kind='experience'",
                    &[key(e.experience)],
                )?
                .is_none()
            {
                return Ok(None);
            }
            if !scope.history {
                // Do not reintroduce an obsolete rule through an episode.
                if !store::incoming(conn, e.experience, &["previous_experience"])?.is_empty() {
                    return Ok(None);
                }
                for id in store::incoming(conn, e.experience, &["in_experience"])? {
                    if let Some(Document {
                        fact: Fact::Knowledge(k),
                        ..
                    }) = store::fetch(conn, id)?
                        && !k.applies_in(scope.goal, scope.experience)
                    {
                        return Ok(None);
                    }
                }
            }
            hit.text = e.summary();
            hit.historical = true;
            hit.sources = e.sources.iter().take(16).copied().collect();
            (e.retention.remaining(now), 0.62, false)
        }
        _ => return Ok(None),
    };
    Ok(Some(Verified {
        hit,
        searchable: doc.fact.index_text(),
        strength,
        confidence,
        priority,
        directly_applicable,
    }))
}

pub(super) fn quote(conn: &mut Connection, scope: &Scope<'_>, source: Id) -> Result<Option<Hit>> {
    if !scope.quotes {
        return Ok(None);
    }
    let Some(Document {
        fact: Fact::Observation(o),
        ..
    }) = store::fetch(conn, source)?
    else {
        return Ok(None);
    };
    if !matches!(o.coverage, Coverage::Full | Coverage::Partial)
        || (o.actor != Actor::User && scope.target != Some(source))
    {
        return Ok(None);
    }
    let Some(Document {
        id,
        version,
        fact: Fact::Original(original),
        ..
    }) = store::fetch(conn, original_id(source))?
    else {
        return Ok(None);
    };
    if original.observation != source || original.experience != o.experience {
        return Ok(None);
    }
    let text: String = original.text.chars().take(1800).collect();
    let partial = o.coverage == Coverage::Partial || text.len() < original.text.len();
    Ok(Some(Hit {
        reference: Reference {
            id,
            revision: version,
            form: Representation::Original,
        },
        text,
        origin: None,
        validity: None,
        scope: None,
        conditions: Vec::new(),
        only_here: false,
        exceptions: vec![],
        sources: vec![source],
        historical: true,
        verbatim: true,
        actor: Some(o.actor),
        partial,
    }))
}

pub(super) fn replay(
    conn: &mut Connection,
    scope: &Scope<'_>,
    reference: Reference,
) -> Result<Option<Hit>> {
    if reference.form == Representation::Original {
        let Some(Document {
            fact: Fact::Original(o),
            version,
            ..
        }) = store::fetch(conn, reference.id)?
        else {
            return Ok(None);
        };
        if version == reference.revision {
            return quote(conn, scope, o.observation);
        }
        return Ok(None);
    }
    Ok(candidate(conn, scope, reference.id, Some(reference.revision))?.map(|v| v.hit))
}

/// Explicit user instructions always outrank inferences. Transferable
/// principles require positive evidence that the present conditions match.
pub(super) fn score(v: &Verified, cues: &std::collections::BTreeSet<String>, prior: f64) -> f64 {
    let relevance = text::relevance(cues, &v.searchable);
    let explicit = if v.priority { 2.0 } else { 0.0 };
    let form = if v.hit.reference.form == Representation::Knowledge {
        0.35
    } else {
        0.0
    };
    explicit + form + prior + 1.7 * relevance + 0.28 * v.strength + 0.18 * v.confidence
}
