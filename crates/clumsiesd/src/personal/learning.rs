//! Resolve proposals to observations inside the active library. This is the
//! only entry for learned semantic assertions, including model suggestions.
mod provenance;
use super::{
    Error, Result, now,
    observation::SourceAccess,
    store::{self, Connection, Store},
    world::{self, Catalog, Focus},
};
use clumsies_bridge::api::Proposal;
use clumsies_memory::{
    Id, RuleError, Timestamp,
    experience::{Actor, Observation},
    formation,
    knowledge::{Evidence, Knowledge, Meaning, Origin, Relation, Validity},
    record::{Document, Fact},
    world::{Claim, Entity, Participant, ProjectScope},
};

pub(super) fn from_message(
    conn: &mut Connection,
    event: &Observation,
    input: &str,
    access: SourceAccess,
    at: Timestamp,
    catalog: &Catalog,
) -> Result<Vec<Id>> {
    if event.actor != Actor::User {
        return Ok(vec![]);
    }
    if let Some(changes) = super::identity::clarify(conn, event, input, at)? {
        return Ok(changes);
    }
    if let Some(cue) = formation::withdrawal(input) {
        let focus = catalog.focus(&cue, event.observed_in.as_ref());
        return Ok(withdraw(conn, &cue, event, at, &focus)?
            .into_iter()
            .collect());
    }
    if let Some(link) = super::identity::resolve_reference(conn, event, input, catalog)? {
        return assert_suggestions(
            conn,
            &link.source,
            access,
            at,
            link.suggestions,
            Some(link.basis),
            (&link.text, catalog),
        );
    }
    assert_suggestions(
        conn,
        event,
        access,
        at,
        catalog.understand(input, event.observed_in.as_ref()),
        None,
        (input, catalog),
    )
}

fn assert_suggestions(
    conn: &mut Connection,
    event: &Observation,
    access: SourceAccess,
    at: Timestamp,
    suggestions: Vec<formation::Suggestion>,
    basis: Option<Evidence>,
    original: (&str, &Catalog),
) -> Result<Vec<Id>> {
    let mut changed = Vec::new();
    let mut updated_names = None;
    let occurred = event.occurred_at.unwrap_or(at);
    for suggestion in suggestions {
        let mut id = suggestion.meaning.key();
        let semantic_id = id;
        let dated_fact = event.occurred_at.is_some()
            && suggestion.origin == Origin::Explicit
            && suggestion
                .meaning
                .claim
                .as_ref()
                .is_some_and(|c| !c.is_instruction())
            && formation::choice(&suggestion.meaning).is_some();
        let mut replacements = Vec::new();
        let mut blocked = false;
        let mut newer = Vec::new();
        for other in store::timeline::related(conn, &suggestion.meaning)? {
            let Fact::Knowledge(k) = store::get(conn, other)?.fact else {
                continue;
            };
            let current = k.current();
            // A correction keeps the document identity and can change its
            // semantic key. Replaying either wording must not create a copy.
            if other != semantic_id && current.meaning.key() == semantic_id {
                if !current.bindings.is_empty()
                    && id == semantic_id
                    && current.validity == Validity::Active
                    && k.accepts_repetition(&suggestion.meaning, suggestion.origin)
                {
                    id = other;
                } else {
                    blocked = true;
                    break;
                }
            }
            if other == id {
                if dated_fact {
                    newer.extend(
                        k.history()
                            .iter()
                            .chain([current])
                            .filter(|r| {
                                r.validity != Validity::Revoked && r.time().valid_at > occurred
                            })
                            .cloned(),
                    );
                }
                continue;
            }
            for revision in k.history().iter().chain([current]) {
                if revision.validity == Validity::Revoked
                    || !conflicts_with(&revision.meaning, &suggestion.meaning)
                {
                    continue;
                }
                let period = revision.time();
                if period.invalid_at.is_some_and(|end| end <= occurred) {
                    continue;
                }
                if occurred < period.valid_at {
                    newer.push(revision.clone());
                    continue;
                }
                // Guesses, undated imports and transcripts cannot override
                // an owner correction or choose between simultaneous imports.
                if suggestion.origin != Origin::Explicit
                    || event.occurred_at.is_none()
                    || revision.origin == Origin::Corrected
                {
                    blocked = true;
                    break;
                }
                if period.valid_at < occurred
                    || (access == SourceAccess::Host && revision.id == current.id)
                {
                    replacements.push((other, revision.id));
                }
            }
            if blocked {
                break;
            }
        }
        if blocked {
            continue;
        }
        let evidence = Evidence {
            mentions: if event.coverage == clumsies_memory::experience::Coverage::Full {
                world::locate(
                    original.0,
                    &suggestion.meaning,
                    Some(updated_names.as_ref().unwrap_or(original.1)),
                )
            } else {
                vec![]
            },
            recorded_at: Some(at),
            experience: event.experience,
            observation: event.source.id(),
            relation: Relation::Supports,
            qualification: None,
        };
        let mut existing = store::fetch(conn, id)?.map(|d| d.fact);
        let mut timeline = None;
        if dated_fact && let Some(Fact::Knowledge(k)) = &existing {
            let current = k.current();
            let backfill = !newer.is_empty() || occurred < current.time().valid_at;
            let repeated = access == SourceAccess::Import && occurred > current.time().valid_at;
            if backfill || repeated {
                if (backfill && newer.is_empty())
                    || !k.can_insert_fact(&suggestion.meaning, occurred)
                {
                    continue;
                }
                if let Some(Fact::Knowledge(k)) = existing.take() {
                    timeline = Some(k);
                }
            }
        }
        let mut k = match existing {
            None => {
                let mut created = Knowledge::propose(
                    suggestion.meaning,
                    suggestion.origin,
                    evidence,
                    at,
                    event.significance(),
                )?;
                created.establish(occurred, at);
                created
            }
            _ if !newer.is_empty() => continue,
            Some(Fact::Knowledge(mut k))
                if k.accepts_repetition(&suggestion.meaning, suggestion.origin) =>
            {
                let observed = occurred.min(at);
                let out_of_order = observed < k.retention().reinforced_at;
                let applied = match (suggestion.origin, k.current().validity) {
                    (Origin::Explicit, Validity::Revoked) => {
                        access == SourceAccess::Host
                            && k.restate(evidence, occurred, at, event.significance())
                    }
                    (Origin::Explicit, _) => k.declare(evidence, observed, event.significance()),
                    _ => k.observe(evidence, observed, event.significance()),
                };
                if !applied {
                    continue;
                }
                if out_of_order {
                    store::attention::rebuild_retention(conn, &mut k)?;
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
        let closing = world::expired_before(k.current(), &newer, at);
        if !newer.is_empty() && closing.is_none() {
            continue;
        }
        for (other, revision_id) in replacements {
            let Fact::Knowledge(mut previous) = store::get(conn, other)?.fact else {
                continue;
            };
            if previous.current().id == revision_id {
                // Event times can coincide to the millisecond on a live host.
                let end = world::closes(previous.current(), k.current(), at).or_else(|| {
                    (previous.current().time().valid_at == occurred && access == SourceAccess::Host)
                        .then_some(occurred)
                });
                if let Some(end) = end {
                    revoke(conn, other, previous, event, at, end, End::Replacement)?;
                    changed.push(other);
                }
            } else if let Some(old) = previous.history().iter().find(|r| r.id == revision_id)
                && old.validity == Validity::Superseded
                && let Some(end) = world::closes(old, k.current(), at)
            {
                previous.shorten(revision_id, end, at)?;
                store::put(conn, &Document::new(other, Fact::Knowledge(previous), at))?;
            }
        }
        if let Some(mut previous) = timeline {
            previous.insert_fact(k, closing)?;
            k = previous;
        } else if let Some(end) = closing {
            k.expire(end, at)?;
        }
        if let Some(reason) = &basis {
            k.identify(reason.clone(), at)?;
        }
        let named = k
            .current()
            .meaning
            .claim
            .as_deref()
            .is_some_and(|c| c.predicate == "also_known_as");
        store::put(conn, &Document::new(id, Fact::Knowledge(k), at))?;
        if named && closing.is_none() {
            updated_names = Some(Catalog::load(conn, original.0, event.observed_in.as_ref())?);
        }
        // A late, already expired import is available to historical
        // queries, but it changed no currently applicable knowledge.
        if closing.is_none() {
            changed.push(id);
        }
    }
    Ok(changed)
}

/// The projection finds candidates. Confirm the independently decoded
/// statements have the same subject, conditions and application. Additive
/// facts with different objects cannot invalidate one another.
fn conflicts_with(a: &Meaning, b: &Meaning) -> bool {
    if a.only_here || b.only_here {
        return false;
    }
    let (Some(left), Some(right)) = (&a.claim, &b.claim) else {
        return false;
    };
    if matches!(left.application, ProjectScope::Unresolved { .. })
        || left.application.key() != right.application.key()
    {
        return false;
    }
    matches!((formation::choice(a),formation::choice(b)),(Some(x),Some(y))
        if x.slot==y.slot && x.answer!=y.answer)
}

fn withdraw(
    conn: &mut Connection,
    cue: &str,
    event: &Observation,
    at: Timestamp,
    focus: &Focus,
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
        let application = r.meaning.claim.as_ref().map(|c| &c.application);
        if !focus.accepts(application.unwrap_or(&ProjectScope::default()), true)
            || (matches!(application, Some(ProjectScope::AllProjects)) && !cue.contains("所有项目"))
        {
            continue;
        }
        if formation::names_requirement(cue, &r.meaning)
            && event
                .occurred_at
                .is_some_and(|when| when >= r.time().valid_at)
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
    revoke(
        conn,
        id,
        k,
        event,
        at,
        event.occurred_at.unwrap_or(at),
        End::Withdrawal,
    )?;
    Ok(Some(id))
}

enum End {
    Replacement,
    Withdrawal,
}

fn revoke(
    conn: &mut Connection,
    id: Id,
    mut k: Knowledge,
    event: &Observation,
    at: Timestamp,
    end: Timestamp,
    reason: End,
) -> Result<()> {
    k.expire_by(
        end,
        at,
        Evidence {
            mentions: vec![],
            recorded_at: Some(at),
            experience: event.experience,
            observation: event.source.id(),
            relation: Relation::Qualifies,
            qualification: Some(
                match reason {
                    End::Replacement => "后续陈述更新了同一事实或要求",
                    End::Withdrawal => "本人撤销",
                }
                .into(),
            ),
        },
        matches!(reason, End::Replacement),
    )?;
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
        mut meaning,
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
    let mut observations = Vec::new();
    for source in sources {
        let Fact::Observation(o) = store::get(conn, source)?.fact else {
            return Err(RuleError::InvalidTarget.into());
        };
        if host.is_some_and(|name| name != o.source.host)
            || !matches!(store::get(conn, o.experience)?.fact, Fact::Experience(_))
            || (relation == Relation::Supports
                && !(o.actor == Actor::User || principle && o.actor == Actor::Result))
            || (principle
                && relation == Relation::Supports
                && o.coverage == clumsies_memory::experience::Coverage::Partial)
        {
            return Err(Error::Denied);
        }
        observations.push(o);
    }
    if relation == Relation::Supports {
        if principle
            && existing.is_none()
            && !observations
                .iter()
                .any(|o| o.experience != observations[0].experience)
        {
            return Err(RuleError::Invalid("independent observations for a principle").into());
        }
        provenance::check(conn, &mut meaning, &observations)?;
    }
    if existing.is_none() {
        bind_proposal(conn, &mut meaning, &observations, principle, host.is_some())?;
        meaning.validate()?;
    }
    let id = existing.unwrap_or_else(|| meaning.key());
    let mut k = match store::fetch(conn, id)? {
        None if existing.is_none() => None,
        None => return Err(Error::Missing),
        Some(doc) => {
            let Fact::Knowledge(value) = doc.fact else {
                return Err(RuleError::SourceUnavailable.into());
            };
            if existing.is_some() {
                if relation == Relation::Supports
                    && principle != (value.current().origin == Origin::Principle)
                {
                    return Err(Error::Denied);
                }
                let prior = &value.current().meaning;
                if meaning.claim.is_none() {
                    meaning.claim.clone_from(&prior.claim);
                    if relation == Relation::Supports {
                        provenance::check(conn, &mut meaning, &observations)?;
                    }
                }
                let scope = prior
                    .claim
                    .as_ref()
                    .map(|c| c.application.clone())
                    .unwrap_or_default();
                for source in &observations {
                    let actual = source_scope(conn, source)?;
                    if !supports_scope(&actual, &scope) {
                        return Err(Error::Denied);
                    }
                }
            }
            if version.is_some_and(|v| v != doc.version)
                || (value.current().meaning != meaning
                    && (existing.is_some()
                        || !value.accepts_repetition(&meaning, Origin::Inferred)))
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
    let mut out_of_order = false;
    for o in observations {
        let mentions = if relation == Relation::Supports
            && meaning.claim.as_ref().is_some_and(|c| !c.is_instruction())
            && let Some(Document {
                fact: Fact::Original(original),
                ..
            }) = store::fetch(
                conn,
                clumsies_memory::experience::original_id(o.source.id()),
            )?
            && original.experience == o.experience
            && original.observation == o.source.id()
        {
            let names =
                Catalog::for_source(conn, &original.text, o.observed_in.as_ref(), o.source.id())?;
            world::locate(&original.text, &meaning, Some(&names))
        } else {
            vec![]
        };
        let evidence = Evidence {
            mentions,
            recorded_at: Some(at),
            experience: o.experience,
            observation: o.source.id(),
            relation,
            qualification: qualification.clone(),
        };
        if let Some(k) = k.as_mut() {
            let observed = o.occurred_at.unwrap_or(o.seen_at).min(at);
            out_of_order |=
                relation == Relation::Supports && observed < k.retention().reinforced_at;
            changed |= k.observe(evidence, observed, o.significance());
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
            if let Some(created) = k.as_mut() {
                created.establish(o.occurred_at.unwrap_or(o.seen_at), at);
            }
            changed = true;
        }
    }
    if changed {
        let mut k = k.ok_or(RuleError::InvalidTarget)?;
        if out_of_order {
            store::attention::rebuild_retention(conn, &mut k)?;
        }
        store::put(conn, &Document::new(id, Fact::Knowledge(k), at))?;
    }
    Ok(id)
}

fn source_scope(conn: &mut Connection, source: &Observation) -> Result<ProjectScope> {
    let place = source.observed_in.as_ref();
    if source.actor == Actor::User
        && let Some(Document {
            fact: Fact::Original(original),
            ..
        }) = store::fetch(
            conn,
            clumsies_memory::experience::original_id(source.source.id()),
        )?
    {
        let catalog = Catalog::for_source(conn, &original.text, place, source.source.id())?;
        return Ok(catalog.application(&original.text, place, true));
    }
    // Without the original, a mention alone cannot determine applicability.
    if source
        .mentions
        .iter()
        .any(|e| e.kind == "project" && Some(e.id()) != place.map(Entity::id))
    {
        return Err(Error::Denied);
    }
    Ok(ProjectScope::Unspecified {
        observed_in: place.cloned(),
    })
}

fn supports_scope(source: &ProjectScope, target: &ProjectScope) -> bool {
    if matches!(source, ProjectScope::Unresolved { .. }) {
        return false;
    }
    if source.key() == target.key() {
        return true;
    }
    matches!(target,ProjectScope::Projects{projects} if projects.len()==1 &&
        matches!(source,ProjectScope::Unspecified{observed_in:Some(p)} if p.id()==projects[0].id()))
}

/// A model or tool cannot manufacture a global instruction, an identity
/// binding or corroboration by pooling unrelated projects. Resolve names in
/// the current library, after the worker has rechecked all input versions.
fn bind_proposal(
    conn: &mut Connection,
    meaning: &mut Meaning,
    sources: &[Observation],
    principle: bool,
    host: bool,
) -> Result<()> {
    let first = sources.first().ok_or(RuleError::InvalidTarget)?;
    let place = first.observed_in.as_ref();
    let scopes = sources
        .iter()
        .map(|o| source_scope(conn, o))
        .collect::<Result<Vec<_>>>()?;
    let scope = &scopes[0];
    let common = scopes.iter().all(|other| other.key() == scope.key())
        && !matches!(
            scope,
            ProjectScope::AllProjects | ProjectScope::Unresolved { .. }
        );
    let Some(claim) = meaning.claim.as_mut() else {
        if !common {
            return Err(Error::Denied);
        }
        meaning.claim = Some(Box::new(Claim {
            attribute: None,
            predicate: if principle { "principle" } else { "prefers" }.into(),
            participants: vec![Participant::new("subject", Entity::named("person", "本人"))],
            application: scope.clone(),
        }));
        return Ok(());
    };
    if matches!(
        claim.application,
        ProjectScope::AllProjects | ProjectScope::Unresolved { .. }
    ) || claim
        .entities()
        .any(|(_, e)| !e.aliases.is_empty() || e.identity.is_some() || e.anchor.is_some())
        || principle != (claim.predicate == "principle")
    {
        return Err(Error::Denied);
    }
    let labels = claim.index_text();
    let catalog = Catalog::for_source(conn, &labels, place, first.source.id())?;
    let endpoints = claim
        .participants
        .iter()
        .map(|p| (p.role.clone(), p.entity.name.clone()))
        .collect::<Vec<_>>();
    for p in &mut claim.participants {
        if claim.attribute.is_some() {
            p.entity = catalog.unique(&p.entity.name).ok_or(Error::Denied)?.clone();
            p.entity.aliases.clear();
            continue;
        }
        let other = endpoints
            .iter()
            .find(|(role, _)| {
                matches!(
                    (p.role.as_str(), role.as_str()),
                    ("subject", "object") | ("object", "subject")
                )
            })
            .map(|(_, name)| name.as_str());
        p.entity = catalog
            .resolve_endpoint(&p.entity.kind, &p.entity.name, other)
            .ok_or(Error::Denied)?;
    }
    match &mut claim.application {
        ProjectScope::Projects { projects } => {
            for project in projects {
                *project = catalog
                    .resolve("project", &project.name)
                    .ok_or(Error::Denied)?;
            }
            if host
                && scopes
                    .iter()
                    .any(|s| !supports_scope(s, &claim.application))
            {
                return Err(Error::Denied);
            }
        }
        ProjectScope::Unspecified { .. } if common => claim.application = scope.clone(),
        _ => return Err(Error::Denied),
    }
    Ok(())
}

/// Narrow the situation and update its machine-readable applicability at
/// the same time. A client may send explicit groups for nonliteral cues.
pub(super) fn constrain(
    conn: &mut Connection,
    meaning: &mut Meaning,
    prior: &Meaning,
) -> Result<()> {
    // Older clients do not send graph fields when editing the wording.
    if meaning.claim.is_none() {
        meaning.claim.clone_from(&prior.claim);
    }
    if let Some(claim) = meaning.claim.as_mut() {
        if matches!(claim.application, ProjectScope::Unresolved { .. }) {
            return Err(RuleError::Invalid("unresolved reference").into());
        }
        let catalog = Catalog::for_source(
            conn,
            &format!("{} {}", claim.index_text(), meaning.statement),
            None,
            prior.key(),
        )?;
        let original = prior.claim.as_deref();
        let stated = claim.participants.clone();
        for p in &mut claim.participants {
            if original.is_some_and(|c| c.participants.contains(p)) {
                continue;
            }
            if p.entity.anchor.is_some()
                || p.entity.identity.is_some()
                || !p.entity.aliases.is_empty()
            {
                return Err(Error::Denied);
            }
            let peer = stated.iter().find(|q| {
                matches!(
                    (p.role.as_str(), q.role.as_str()),
                    ("subject", "object") | ("object", "subject")
                )
            });
            p.entity = catalog
                .resolve_endpoint(
                    &p.entity.kind,
                    &p.entity.name,
                    peer.map(|q| q.entity.name.as_str()),
                )
                .ok_or(RuleError::Invalid("ambiguous participant"))?;
        }
        if let ProjectScope::Projects { projects } = &mut claim.application {
            for p in projects {
                let kept = prior
                    .claim
                    .as_ref()
                    .is_some_and(|c| c.application.projects().contains(p));
                if !kept {
                    if p.identity.is_some() || p.anchor.is_some() || !p.aliases.is_empty() {
                        return Err(Error::Denied);
                    }
                    *p = catalog
                        .resolve("project", &p.name)
                        .ok_or(RuleError::Invalid("ambiguous project"))?;
                }
            }
        }
        if let Some(old) = prior.claim.as_deref()
            && old.predicate == claim.predicate
            && old.participants == claim.participants
            && meaning.statement != prior.statement
        {
            // Correcting the text must not leave searchable edges asserting
            // an obsolete object. Reparse a concrete declaration, or retain
            // the owner's wording with no additional invented participants.
            if !old.is_instruction() {
                let place = old.application.projects().first();
                let mut candidates = catalog.understand(&meaning.statement, place);
                let replacement = if candidates.len() == 1 {
                    candidates
                        .pop()
                        .and_then(|s| s.meaning.claim)
                        .filter(|c| !c.is_instruction())
                } else {
                    None
                };
                if old.attribute.is_some()
                    && replacement
                        .as_ref()
                        .is_none_or(|c| c.attribute.is_none() || c.participants != old.participants)
                {
                    return Err(Error::Denied);
                }
                if let Some(mut revised) = replacement {
                    if old.application != claim.application {
                        revised.application = claim.application.clone();
                    }
                    *claim = revised;
                } else {
                    claim.attribute = None;
                    claim.predicate = "states".into();
                    claim.participants =
                        vec![Participant::new("subject", Entity::named("person", "本人"))];
                }
                if meaning.guidance == prior.guidance {
                    meaning.guidance = meaning.statement.clone();
                }
            } else {
                claim.participants.retain(|p| {
                    p.role == "subject"
                        || (p.role == "activity" && meaning.scope == p.entity.name)
                        || meaning.statement.contains(&p.entity.name)
                });
            }
        }
    }
    if meaning.scope != prior.scope
        && (meaning.conditions == prior.conditions || meaning.conditions.is_empty())
    {
        let new_scope = meaning.scope.clone();
        meaning.constrain(&new_scope);
    }
    Ok(())
}
