//! The graph returns hints. Only a current, authorized document can supply
//! text. A historical description has no authority over the current task.
use super::{
    Result,
    store::{self, Connection},
};
use clumsies_memory::{
    Id, Timestamp,
    experience::{Actor, Coverage, episode_id, original_id},
    knowledge::{Origin, Validity},
    recall::{Hit, Reference, Representation},
    record::{Document, Fact},
    text,
    world::{Claim, Entity, ProjectScope},
};
use std::collections::BTreeSet;
use store::{Fields, Statements, key};

pub(super) struct Scope<'a> {
    pub goal: &'a str,
    pub focus: Option<&'a crate::personal::world::Focus>,
    pub as_of: Option<Timestamp>,
    pub known_at: Option<Timestamp>,
    pub experience: Option<Id>,
    pub history: bool,
    pub quotes: bool,
    pub target: Option<Id>,
}

impl Scope<'_> {
    fn accepts(&self, claim: Option<&Claim>) -> bool {
        let Some(focus) = self.focus else { return true };
        match claim {
            None => focus.accepts(&ProjectScope::default(), true),
            Some(c)
                if !c.is_instruction()
                    && !focus.explicit
                    && !focus.ambiguous
                    && c.participants
                        .iter()
                        .any(|p| focus.mentioned.contains(&p.entity.id())) =>
            {
                true
            }
            Some(c)
                if !c.is_instruction()
                    && !focus.ambiguous
                    && !focus.indirect
                    && c.participants
                        .iter()
                        .any(|p| focus.illustrations.contains(&p.entity.id())) =>
            {
                true
            }
            Some(c) if focus.across && !c.is_instruction() && focus.mentioned.is_empty() => {
                c.participants.iter().any(|p| p.entity.kind == "project")
            }
            Some(c) if focus.indirect && !c.is_instruction() => via(focus, c).is_some(),
            Some(c) if focus.indirect => matches!(c.application, ProjectScope::AllProjects),
            Some(c) => focus.accepts(&c.application, c.is_instruction()),
        }
    }

    fn accepts_observation(&self, project: Option<&Entity>) -> bool {
        self.focus.is_none_or(|focus| {
            !focus.indirect
                && focus.accepts(
                    &ProjectScope::Unspecified {
                        observed_in: project.cloned(),
                    },
                    false,
                )
        })
    }

    fn relation_matches(&self, c: &Claim, statement: &str) -> bool {
        let Some(focus) = self.focus else { return true };
        let participant = c
            .participants
            .iter()
            .any(|p| focus.mentioned.contains(&p.entity.id()));
        let query = self.goal.to_lowercase();
        if participant && focus.indirect {
            return focus.links.is_empty() || focus.links.contains(&c.predicate.as_str());
        }
        if participant || focus.overview(&query) {
            return true;
        }
        // When following a link, only the second clause describes what
        // to look up about that project. Do not return unrelated developers.
        let query = if via(focus, c).is_some() {
            ["的项目", "的仓库"]
                .iter()
                .find_map(|marker| query.split_once(marker).map(|(_, q)| q))
                .unwrap_or(&query)
        } else {
            &query
        };
        if focus.requested.contains(&c.predicate.as_str()) {
            return true;
        }
        // A project label selects a subgraph. Counting the same label as
        // lexical evidence would make every edge about that project relevant.
        let mut content = clumsies_memory::world::name_key(statement);
        for (_, project) in c.entities().filter(|(_, e)| e.kind == "project") {
            for name in project.names() {
                content = content.replace(&clumsies_memory::world::name_key(name), " ");
            }
        }
        let content = content
            .replace("项目", " ")
            .replace("仓库", " ")
            .replace("project", " ");
        let terms = crate::personal::world::relation_terms(query);
        text::relevance(&terms, &content) > 0.
    }
}

fn via(focus: &crate::personal::world::Focus, c: &Claim) -> Option<Reference> {
    if c.is_instruction()
        || c.participants
            .iter()
            .any(|p| focus.mentioned.contains(&p.entity.id()))
    {
        return None;
    }
    c.participants
        .iter()
        .filter(|p| p.entity.kind == "project")
        .find_map(|p| focus.paths.get(&p.entity.id()).copied())
}

pub(super) struct Verified {
    pub hit: Hit,
    pub searchable: String,
    pub strength: f64,
    pub confidence: f64,
    pub priority: bool,
    pub choice: Option<(clumsies_memory::formation::Choice, u8)>,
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
        meaning_version: None,
        via: None,
        reference: Reference {
            id: doc.id,
            revision: doc.version,
            form: Representation::Episode,
        },
        text: String::new(),
        origin: None,
        validity: None,
        scope: None,
        claim: None,
        observed_in: None,
        period: None,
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
    let mut choice = None;
    let mut historical_index = None;
    let (strength, confidence, priority) = match &doc.fact {
        Fact::Knowledge(k) => {
            let Some(r) = k.at_times(scope.as_of, scope.known_at) else {
                return Ok(None);
            };
            let r = r.known_by(scope.known_at);
            let claim = r.meaning.claim.as_deref();
            if r.validity == Validity::Revoked
                || !scope.accepts(claim)
                || (!scope.history && !k.applies_in(scope.goal, scope.experience))
            {
                return Ok(None);
            }
            let m = &r.meaning;
            directly_applicable = if let Some(c) = claim
                && !c.is_instruction()
            {
                let relevant = scope.relation_matches(c, &m.statement);
                if !relevant && scope.target != Some(doc.id) {
                    return Ok(None);
                }
                relevant
            } else {
                !m.conditions.is_empty()
                    || m.only_here
                    || (m.scope == "通用" && matches!(m.topic.as_str(), "表达方式" | "工作习惯"))
            };
            // A partially replicated claim cannot act as a fully verified
            // preference while its underlying observations are still missing.
            for id in r.identification_sources() {
                let Some(qualifier) = r.evidence.iter().find(|e| e.observation == id) else {
                    return Ok(None);
                };
                if conn
                    .one(
                        "SELECT o.id FROM records o JOIN records e ON o.parent=e.id
                     WHERE o.id=$1 AND o.kind='observation' AND o.deleted=false
                     AND e.id=$2 AND e.kind='experience' AND e.deleted=false",
                        &[key(id), key(qualifier.experience)],
                    )?
                    .is_none()
                {
                    return Ok(None);
                }
            }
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
                _ if scope.history && !scope.focus.is_some_and(|f| f.indirect) => 1,
                _ => 2,
            };
            if support < required {
                return Ok(None);
            }
            if scope.as_of.is_some() || scope.known_at.is_some() {
                historical_index = Some(m.index_text());
            }
            hit.claim = m.claim.clone();
            hit.via = scope.focus.and_then(|f| claim.and_then(|c| via(f, c)));
            hit.period = Some(r.time());
            hit.reference.form = Representation::Knowledge;
            hit.origin = Some(r.origin);
            hit.validity = Some(r.validity);
            hit.scope = Some(m.scope.clone());
            hit.conditions = m.conditions.clone();
            hit.only_here = m.only_here;
            hit.exceptions = m.exceptions.clone();
            hit.sources = r.evidence.iter().take(12).map(|e| e.observation).collect();
            hit.meaning_version = Some(r.id);
            hit.text = r.offered_text(scope.history);
            let priority = r.origin.is_explicit() && r.validity == Validity::Active;
            if !scope.history
                && let Some(key) = clumsies_memory::formation::choice(m)
            {
                let specificity = match claim.map(|c| &c.application) {
                    _ if m.only_here => 5,
                    Some(ProjectScope::Projects { projects }) if projects.len() == 1 => 4,
                    Some(ProjectScope::Projects { .. }) => 3,
                    Some(ProjectScope::AllProjects) => 2,
                    _ => 1,
                };
                choice = Some((
                    key,
                    2 * specificity
                        + 10 * u8::from(priority)
                        + u8::from(r.origin == Origin::Corrected),
                ));
            }
            (
                if priority && claim.is_none_or(Claim::is_instruction) {
                    1.
                } else {
                    k.retention().remaining(now)
                },
                r.confidence,
                priority,
            )
        }
        Fact::Episode(e) => {
            if scope.as_of.is_some()
                || scope.known_at.is_some()
                || (scope.focus.is_some()
                    && (e.mixed_projects || !scope.accepts_observation(e.observed_in.as_ref())))
            {
                return Ok(None);
            }
            hit.observed_in = e.observed_in.clone();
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
                // Older hooks and partial imports can contain just tool activity.
                // Keep these records available for inspection, not automatic recall.
                if conn
                    .one(
                        "SELECT id FROM records WHERE parent=$1 AND kind='observation'
                         AND deleted=false AND actor='user' LIMIT 1",
                        &[key(e.experience)],
                    )?
                    .is_none()
                {
                    return Ok(None);
                }
                // Do not reintroduce an obsolete rule through an episode.
                if !store::incoming(conn, e.experience, &["previous_experience"])?.is_empty() {
                    return Ok(None);
                }
                for id in store::incoming(conn, e.experience, &["in_experience"])? {
                    if let Some(Document {
                        fact: Fact::Knowledge(k),
                        ..
                    }) = store::fetch(conn, id)?
                    {
                        let m = &k.current().meaning;
                        let claim = m.claim.as_deref();
                        if !k.applies_in(scope.goal, scope.experience)
                            || !scope.accepts(claim)
                            || claim.is_some_and(|c| !c.is_instruction() && !scope.relation_matches(c,&m.statement))
                            // Competing answers are arbitrated as knowledge.
                            // A summary must not reintroduce the losing text.
                            || clumsies_memory::formation::choice(m).is_some()
                        {
                            return Ok(None);
                        }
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
        searchable: historical_index.unwrap_or_else(|| doc.fact.index_text()),
        strength,
        confidence,
        priority,
        choice,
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
    if !scope.accepts_observation(o.observed_in.as_ref())
        || scope.known_at.is_some_and(|at| o.seen_at > at)
        || scope
            .as_of
            .is_some_and(|at| o.occurred_at.unwrap_or(o.seen_at) > at)
        || !matches!(o.coverage, Coverage::Full | Coverage::Partial)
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
    let text = original.quotation();
    let partial = o.coverage == Coverage::Partial || text.len() < original.text.len();
    Ok(Some(Hit {
        meaning_version: None,
        via: None,
        reference: Reference {
            id,
            revision: version,
            form: Representation::Original,
        },
        text,
        origin: None,
        validity: None,
        scope: None,
        claim: None,
        observed_in: o.observed_in,
        period: None,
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
