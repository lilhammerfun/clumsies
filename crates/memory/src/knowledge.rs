//! The semantic memory aggregate owns validity, revisions and evidence.
//! An interpretation can be corrected without rewriting the observation.
mod binding;
pub use binding::Binding;

use crate::{
    Id, RuleError, Timestamp,
    retention::{Retention, Significance},
    stable_id,
    text::normalized,
};
use serde::{Deserialize, Serialize};
use std::collections::BTreeSet;

#[derive(Clone, Copy, Debug, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "snake_case")]
pub enum Origin {
    Explicit,
    Inferred,
    Principle,
    Corrected,
}

impl Origin {
    pub fn is_explicit(self) -> bool {
        matches!(self, Self::Explicit | Self::Corrected)
    }
}

#[derive(Clone, Copy, Debug, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "snake_case")]
pub enum Validity {
    Candidate,
    Active,
    NeedsClarification,
    Superseded,
    Revoked,
}

#[cfg_attr(feature = "schema", derive(schemars::JsonSchema))]
#[derive(Clone, Debug, Serialize, Deserialize, PartialEq, Eq)]
#[serde(deny_unknown_fields)]
pub struct Meaning {
    pub topic: String,
    pub title: String,
    pub statement: String,
    pub scope: String,
    /// A one-off decision can be recalled in its own episode or as history.
    #[serde(default)]
    pub only_here: bool,
    /// Each inner group is a set of synonyms, all groups have to match.
    #[serde(default)]
    pub conditions: Vec<Vec<String>>,
    #[serde(default)]
    pub exceptions: Vec<String>,
    pub guidance: String,
    #[serde(default)]
    pub rationale: String,
    /// Absent in older libraries; an unqualified legacy record is never a
    /// declaration that it applies to every project.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub claim: Option<Box<crate::world::Claim>>,
}

impl Meaning {
    /// Both delivery and the owner's review must use identical wording.
    /// A historical statement carries no instruction for a new task.
    pub fn offered_text(&self, historical: bool) -> String {
        let mut text = self.statement.clone();
        if !historical && self.statement != self.guidance {
            text.push('\n');
            text.push_str(&self.guidance);
        }
        if !self.rationale.is_empty() {
            text.push('\n');
            text.push_str(&self.rationale);
        }
        text
    }

    pub fn validate(&self) -> Result<(), RuleError> {
        if let Some(claim) = &self.claim {
            claim.validate()?;
        }
        for (s, n) in [
            (&self.topic, 36),
            (&self.title, 80),
            (&self.statement, 2048),
            (&self.scope, 300),
            (&self.guidance, 2048),
        ] {
            if s.trim().is_empty() || s.chars().count() > n {
                return Err(RuleError::Invalid("meaning or limits"));
            }
        }
        if self.rationale.len() > 4096
            || self.conditions.len() > 8
            || self.exceptions.len() > 16
            || self.conditions.iter().any(|g| g.is_empty() || g.len() > 16)
            || self
                .conditions
                .iter()
                .flatten()
                .chain(&self.exceptions)
                .any(|t| t.len() > 256 || normalized(t).is_empty())
        {
            return Err(RuleError::Invalid("conditions or exceptions"));
        }
        Ok(())
    }
    pub fn key(&self) -> Id {
        if let Some(claim) = &self.claim {
            // Descriptive relations are identified by their participants and
            // predicate. Instructions still need their exact content.
            let wording = if claim.is_instruction()
                || (claim.attribute.is_none()
                    && claim.predicate != "also_known_as"
                    && !claim.participants.iter().any(|p| p.role == "object"))
            {
                crate::world::name_key(&self.statement)
            } else {
                String::new()
            };
            let mut parts = vec![
                claim.key(),
                wording,
                crate::world::name_key(&self.scope),
                self.only_here.to_string(),
            ];
            let mut groups: Vec<_> = self
                .conditions
                .iter()
                .map(|group| {
                    let mut terms: Vec<_> = group.iter().map(|v| normalized(v)).collect();
                    terms.sort();
                    terms.join("|")
                })
                .collect();
            groups.sort();
            parts.extend(groups);
            let mut exceptions: Vec<_> = self.exceptions.iter().map(|v| normalized(v)).collect();
            exceptions.sort();
            parts.push(format!("except:{}", exceptions.join("|")));
            return stable_id(
                "claim",
                &parts.iter().map(String::as_str).collect::<Vec<_>>(),
            );
        }
        // Keep the pre-graph identifier for legacy records and proposals.
        stable_id(
            "meaning",
            &[&normalized(&self.statement), &normalized(&self.scope)],
        )
    }
    pub fn applicable(&self, goal: &str) -> bool {
        let goal = normalized(goal);
        let hit = |s: &String| {
            let phrase = normalized(s);
            if phrase.is_ascii() {
                format!(" {goal} ").contains(&format!(" {phrase} "))
            } else {
                goal.contains(&phrase)
            }
        };
        !self.exceptions.iter().any(hit)
            && self.conditions.iter().all(|group| group.iter().any(hit))
    }
    pub fn index_text(&self) -> String {
        let mut value = format!(
            "{} {} {} {} {} {}",
            self.topic, self.title, self.statement, self.scope, self.guidance, self.rationale
        );
        if let Some(claim) = &self.claim {
            value.push(' ');
            value.push_str(&claim.index_text());
        }
        value
    }

    /// Free text restrictions are literal by default. Splitting a Chinese
    /// condition into bigrams would let a single common word grant relevance.
    pub fn constrain(&mut self, scope: &str) {
        self.scope = scope.trim().to_owned();
        let cue = normalized(scope);
        self.only_here = crate::text::contains_any(
            &cue,
            &[
                "只限这次",
                "这一次",
                "这次",
                "本次",
                "仅此",
                "这回",
                "this time",
                "this task",
                "this session",
            ],
        );
        self.conditions = if self.only_here
            || matches!(
                cue.as_str(),
                "通用" | "不限" | "全部" | "所有任务" | "global" | "all"
            ) {
            vec![]
        } else {
            vec![vec![cue]]
        };
    }
}

#[cfg_attr(feature = "schema", derive(schemars::JsonSchema))]
#[derive(Clone, Copy, Debug, Serialize, Deserialize, PartialEq, Eq, PartialOrd, Ord)]
#[serde(rename_all = "snake_case")]
pub enum Relation {
    Supports,
    Contradicts,
    Qualifies,
}

#[derive(Clone, Debug, Serialize, Deserialize, PartialEq, Eq)]
#[serde(deny_unknown_fields)]
pub struct Evidence {
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub mentions: Vec<crate::world::Mention>,
    /// Time at which this observation became linked to the statement.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub recorded_at: Option<Timestamp>,
    pub experience: Id,
    pub observation: Id,
    pub relation: Relation,
    #[serde(default)]
    pub qualification: Option<String>,
}

/// Two clocks: the interval in the world and the interval in the library.
/// Endpoints are exclusive. Missing times on old records fall back to `at`.
#[derive(Debug, Clone, Copy, Serialize, Deserialize, PartialEq, Eq)]
#[serde(deny_unknown_fields)]
pub struct Period {
    pub valid_at: Timestamp,
    pub invalid_at: Option<Timestamp>,
    pub recorded_at: Timestamp,
    pub expired_at: Option<Timestamp>,
}

impl Period {
    pub fn start(valid_at: Timestamp, recorded_at: Timestamp) -> Self {
        Self {
            valid_at,
            recorded_at,
            invalid_at: None,
            expired_at: None,
        }
    }
    pub fn visible(self, as_of: Option<Timestamp>, known_at: Option<Timestamp>) -> bool {
        if known_at.is_some_and(|t| t < self.recorded_at) {
            return false;
        }
        let effective = as_of.or(known_at).unwrap_or(Timestamp::MAX);
        effective >= self.valid_at
            && (self.invalid_at.is_none_or(|end| effective < end)
                || known_at
                    .zip(self.expired_at)
                    .is_some_and(|(t, end)| t < end))
    }
    pub fn known_by(mut self, cutoff: Option<Timestamp>) -> Self {
        if cutoff.zip(self.expired_at).is_some_and(|(t, end)| t < end) {
            self.invalid_at = None;
            self.expired_at = None;
        }
        self
    }
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub struct Revision {
    /// The latest attribution of each changed participant, in edit order.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub bindings: Vec<Binding>,
    /// Evidence resolving a pronoun or an otherwise ambiguous reference.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub identified_by: Option<Id>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub period: Option<Period>,
    /// Endpoints learned before an out-of-order source narrowed the
    /// effective interval. These are not additional user assertions.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub earlier_periods: Vec<Period>,
    /// A fact displaced by a later value can recur in a dated archive.
    /// Owner withdrawals are never reopened by an import.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub replaced: bool,
    pub id: Id,
    pub at: Timestamp,
    pub origin: Origin,
    pub validity: Validity,
    pub meaning: Meaning,
    pub evidence: Vec<Evidence>,
    pub confidence: f64,
    pub supersedes: Option<Id>,
}

impl Revision {
    pub fn time(&self) -> Period {
        self.period
            .unwrap_or_else(|| Period::start(self.at, self.at))
    }
    fn period_at(&self, cutoff: Option<Timestamp>) -> Period {
        let Some(at) = cutoff else { return self.time() };
        let period = self.time();
        if period.expired_at.is_none_or(|end| end <= at) {
            return period;
        }
        self.earlier_periods
            .iter()
            .rev()
            .find(|p| p.expired_at.is_some_and(|end| end <= at))
            .copied()
            .unwrap_or_else(|| period.known_by(Some(at)))
    }
    /// A query about what was known then must not cite a later
    /// corroboration, revision or withdrawal. The stored revision is immutable.
    pub fn known_by(&self, cutoff: Option<Timestamp>) -> std::borrow::Cow<'_, Self> {
        let Some(cutoff) = cutoff else {
            return std::borrow::Cow::Borrowed(self);
        };
        let mut snapshot = self.clone();
        let prior = self.period_at(Some(cutoff));
        snapshot.period = Some(prior);
        snapshot
            .earlier_periods
            .retain(|p| p.expired_at.is_some_and(|t| t <= cutoff));
        snapshot
            .evidence
            .retain(|e| e.recorded_at.is_none_or(|at| at <= cutoff));
        let still_open = self.time().expired_at.is_some() && prior.expired_at.is_none();
        if still_open && snapshot.validity == Validity::Superseded {
            snapshot.validity = Validity::Active;
        }
        if still_open || snapshot.evidence.len() != self.evidence.len() {
            snapshot.evaluate();
        }
        std::borrow::Cow::Owned(snapshot)
    }
    fn independent(&self) -> BTreeSet<Id> {
        self.evidence
            .iter()
            .filter(|v| v.relation == Relation::Supports)
            .map(|e| e.experience)
            .collect()
    }
    fn evaluate(&mut self) {
        let n = self.independent().len();
        if self.validity == Validity::Revoked {
            return;
        }
        if self.origin == Origin::Corrected {
            // A direct correction is itself sufficient even after the earlier
            // source disappears. New counterexamples are evaluated separately.
            self.confidence = 1.0;
            return;
        }
        self.confidence = if self.origin.is_explicit() {
            1.0
        } else {
            (0.4 + 0.16 * n as f64).min(0.95)
        };
        self.validity = if self
            .evidence
            .iter()
            .any(|v| v.relation == Relation::Contradicts)
            || n == 0
            || self.meaning.claim.as_ref().is_some_and(|claim| {
                matches!(
                    claim.application,
                    crate::world::ProjectScope::Unresolved { .. }
                )
            }) {
            Validity::NeedsClarification
        } else if self.origin.is_explicit() || n >= 2 {
            Validity::Active
        } else {
            Validity::Candidate
        };
    }
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub struct Knowledge {
    current: Revision,
    history: Vec<Revision>,
    retention: Retention,
}

#[derive(Clone, Debug, Serialize, Deserialize, PartialEq, Eq)]
#[serde(tag = "operation", rename_all = "snake_case", deny_unknown_fields)]
pub enum Change {
    Correct { meaning: Box<Meaning> },
    Revoke,
    Resume,
    Protect { enabled: bool },
}

impl Knowledge {
    pub fn propose(
        meaning: Meaning,
        origin: Origin,
        evidence: Evidence,
        at: Timestamp,
        signal: Significance,
    ) -> Result<Self, RuleError> {
        meaning.validate()?;
        if origin == Origin::Corrected
            || evidence.relation != Relation::Supports
            || (origin == Origin::Principle && meaning.rationale.trim().is_empty())
        {
            return Err(RuleError::Invalid("initial evidence or origin"));
        }
        let mut current = Revision {
            bindings: vec![],
            identified_by: None,
            period: Some(Period::start(at, at)),
            earlier_periods: Vec::new(),
            replaced: false,
            id: Id::new_v4(),
            at,
            origin,
            validity: Validity::Candidate,
            meaning,
            evidence: vec![evidence],
            confidence: 0.0,
            supersedes: None,
        };
        current.evaluate();
        Ok(Self {
            current,
            history: Vec::new(),
            retention: Retention::new(at, signal),
        })
    }
    pub fn current(&self) -> &Revision {
        &self.current
    }
    /// Set the two clocks when a fact was learned after the fact took effect.
    pub fn establish(&mut self, valid_at: Timestamp, recorded_at: Timestamp) {
        self.current.period = Some(Period::start(valid_at, recorded_at));
        // Importing an old observation today does not make it recent.
        if self.history.is_empty() && self.current.evidence.len() == 1 {
            self.retention.reinforced_at = valid_at.min(recorded_at);
        }
    }
    pub fn at_times(
        &self,
        as_of: Option<Timestamp>,
        known_at: Option<Timestamp>,
    ) -> Option<&Revision> {
        if as_of.is_none() && known_at.is_none() {
            return Some(&self.current);
        }
        self.history.iter().chain([&self.current]).rev().find(|r| {
            r.validity != Validity::Revoked && r.period_at(known_at).visible(as_of, known_at)
        })
    }
    pub fn history(&self) -> &[Revision] {
        &self.history
    }
    pub fn retention(&self) -> Retention {
        self.retention
    }
    /// Late observations and erased sources change the spacing of independent
    /// episodes. Missing observations during sync cannot stand in for silence.
    pub fn rebuild_retention(
        &mut self,
        signal: impl Fn(Id) -> Option<(Id, Timestamp, Significance)>,
    ) {
        if self.current.origin == Origin::Corrected {
            return;
        }
        let mut history = crate::salience::Observations::default();
        for e in self
            .current
            .evidence
            .iter()
            .filter(|e| e.relation == Relation::Supports)
        {
            let Some((experience, occurred, value)) = signal(e.observation) else {
                return;
            };
            if experience != e.experience {
                return;
            }
            history.add(
                experience,
                occurred.min(e.recorded_at.unwrap_or(occurred)),
                value,
            );
        }
        if let Some(mut revised) = history.retention() {
            revised.protected = self.retention.protected;
            self.retention = revised;
        }
    }
    pub fn support_count(&self) -> usize {
        self.current.independent().len()
    }
    pub fn protected(&self) -> bool {
        self.retention.protected
            || (self.current.validity == Validity::Active && self.current.origin.is_explicit())
    }
    pub fn applies(&self, goal: &str) -> bool {
        self.current.validity == Validity::Active
            && !self.current.meaning.only_here
            && self.current.meaning.applicable(goal)
    }
    pub fn applies_in(&self, goal: &str, experience: Option<Id>) -> bool {
        self.current.validity == Validity::Active
            && (!self.current.meaning.only_here
                || self
                    .current
                    .evidence
                    .iter()
                    .any(|e| Some(e.experience) == experience))
            && self.current.meaning.applicable(goal)
    }
    pub fn validate(&self) -> Result<(), RuleError> {
        self.retention.verify()?;
        if self.current.validity == Validity::Superseded {
            return Err(RuleError::Invalid("current state"));
        }
        for r in self.history.iter().chain([&self.current]) {
            r.meaning.validate()?;
            r.validate_binding()?;
            let period = r.time();
            let mut last_end = period.expired_at;
            let mut last_valid = period.invalid_at;
            for prior in r.earlier_periods.iter().rev() {
                if prior.valid_at != period.valid_at
                    || prior.recorded_at != period.recorded_at
                    || prior
                        .expired_at
                        .is_none_or(|at| at < prior.recorded_at || Some(at) > last_end)
                    || prior
                        .invalid_at
                        .is_none_or(|end| end < prior.valid_at || Some(end) <= last_valid)
                    || last_valid.is_none()
                {
                    return Err(RuleError::Invalid("earlier interval"));
                }
                last_end = prior.expired_at;
                last_valid = prior.invalid_at;
            }
            if (r.replaced && r.validity != Validity::Revoked)
                || period.valid_at < 0
                || period.recorded_at < 0
                || period.invalid_at.is_some_and(|end| end < period.valid_at)
                || period
                    .expired_at
                    .is_some_and(|end| end < period.recorded_at)
                || period.invalid_at.is_some() != period.expired_at.is_some()
                || r.id.is_nil()
                || r.at < 0
                || r.evidence.iter().any(|e| {
                    e.experience.is_nil()
                        || e.mentions.len() > crate::world::Claim::MAX_PARTICIPANTS
                        || e.mentions.iter().any(|m| {
                            m.end <= m.start
                                || r.meaning
                                    .claim
                                    .as_ref()
                                    .is_none_or(|c| m.participant >= c.participants.len())
                        })
                        || e.observation.is_nil()
                        || e.recorded_at.is_some_and(|at| at < 0)
                })
                || !(0.0..=1.0).contains(&r.confidence)
                || r.evidence
                    .iter()
                    .any(|e| e.qualification.as_ref().is_some_and(|v| v.len() > 2048))
                || (r.validity == Validity::Active
                    && r.origin != Origin::Corrected
                    && (r.independent().is_empty()
                        || (!r.origin.is_explicit() && r.independent().len() < 2)))
            {
                return Err(RuleError::Invalid("revision"));
            }
        }
        Ok(())
    }
    fn next(&mut self, at: Timestamp) {
        self.advance(at, at);
    }
    fn advance(&mut self, effective: Timestamp, recorded_at: Timestamp) {
        let mut prior = self.current.clone();
        let mut period = prior.time();
        period.invalid_at = Some(effective.max(period.valid_at));
        period.expired_at = Some(recorded_at.max(period.recorded_at));
        prior.period = Some(period);
        self.current.period = Some(Period::start(effective, recorded_at));
        self.current.earlier_periods.clear();
        self.current.bindings.clear();
        self.current.identified_by = None;
        self.current.replaced = false;
        self.current.supersedes = Some(prior.id);
        self.current.id = Id::new_v4();
        self.current.at = recorded_at;
        if prior.validity != Validity::Revoked {
            prior.validity = Validity::Superseded
        }
        self.history.push(prior);
    }
    /// The caller supplies only verified references to the same personal library.
    pub fn observe(&mut self, e: Evidence, at: Timestamp, mut signal: Significance) -> bool {
        if self.current.validity == Validity::Revoked
            || self
                .current
                .evidence
                .iter()
                .any(|old| old.observation == e.observation && old.relation == e.relation)
        {
            return false;
        }
        // Replaying the source of an old interpretation must not reactivate it.
        if self.history.iter().any(|r| {
            r.evidence
                .iter()
                .any(|old| old.observation == e.observation && old.relation == e.relation)
        }) {
            return false;
        }
        let independent =
            e.relation == Relation::Supports && !self.current.independent().contains(&e.experience);
        let counter = e.relation == Relation::Contradicts;
        if independent {
            signal.independent_repetition = Some(100);
            self.retention.reinforce(at, signal);
        }
        self.current.evidence.push(e);
        if self.current.validity != Validity::NeedsClarification {
            self.current.evaluate()
        }
        if counter {
            self.current.validity = Validity::NeedsClarification
        }
        true
    }
    /// Rephrasing a generated label or explanation does not change an
    /// explicit statement. A different condition, exception, correction or
    /// model inference still needs an exact match to the reviewed meaning.
    pub fn accepts_repetition(&self, meaning: &Meaning, origin: Origin) -> bool {
        let prior = &self.current.meaning;
        prior == meaning
            || (origin == self.current.origin
                && prior.claim.as_ref().is_some_and(|c| !c.is_instruction())
                && prior.key() == meaning.key()
                && prior.guidance == prior.statement
                && meaning.guidance == meaning.statement)
            || (origin == Origin::Explicit
                && self.current.origin == Origin::Explicit
                && prior.statement == meaning.statement
                && prior.scope == meaning.scope
                && prior.claim.as_ref().map(|c| c.key()) == meaning.claim.as_ref().map(|c| c.key())
                && prior.only_here == meaning.only_here
                && prior.conditions == meaning.conditions
                && prior.exceptions == meaning.exceptions)
    }

    /// A repeated preference becomes explicit only when the person actually
    /// states it. A superseded interpretation cannot overwrite a correction.
    pub fn declare(&mut self, e: Evidence, at: Timestamp, signal: Significance) -> bool {
        if self.current.origin == Origin::Corrected
            || matches!(
                self.current.validity,
                Validity::Revoked | Validity::NeedsClarification
            )
            || e.relation != Relation::Supports
            || self
                .current
                .evidence
                .iter()
                .any(|old| old.observation == e.observation && old.relation == e.relation)
        {
            return false;
        }
        if !self.current.origin.is_explicit() {
            self.next(e.recorded_at.unwrap_or(at));
            self.current.origin = Origin::Explicit;
        }
        self.observe(e, at, signal)
    }

    /// Only a new, explicit user statement after withdrawal can start a
    /// fresh revision here. Its sole support is the new statement. The old
    /// evidence still describes history and cannot strengthen the new rule.
    pub fn restate(
        &mut self,
        e: Evidence,
        occurred: Timestamp,
        at: Timestamp,
        signal: Significance,
    ) -> bool {
        if self.current.validity != Validity::Revoked
            || occurred <= self.current.at
            || occurred > at
            || e.relation != Relation::Supports
            || self.history.iter().chain([&self.current]).any(|revision| {
                revision
                    .evidence
                    .iter()
                    .any(|old| old.observation == e.observation)
            })
        {
            return false;
        }
        self.advance(occurred, at);
        self.current.origin = Origin::Explicit;
        self.current.validity = Validity::Active;
        self.current.evidence = vec![e];
        self.current.evaluate();
        let protected = self.retention.protected;
        self.retention = Retention::new(at, signal);
        self.retention.protected = protected;
        true
    }

    pub fn can_insert_fact(&self, meaning: &Meaning, effective: Timestamp) -> bool {
        self.current.origin == Origin::Explicit
            && (self.current.validity == Validity::Active || self.current.replaced)
            && meaning.claim.as_ref().is_some_and(|c| !c.is_instruction())
            && self.accepts_repetition(meaning, Origin::Explicit)
            && !self
                .history
                .iter()
                .chain([&self.current])
                .any(|old| old.validity != Validity::Revoked && old.time().valid_at == effective)
    }

    /// Dated assertions of the same fact have independent evidence. If the
    /// user later imports an intervening value we can close just one interval.
    /// Neither corrections nor withdrawals are interpretations of an archive.
    pub fn insert_fact(
        &mut self,
        mut entry: Self,
        until: Option<Timestamp>,
    ) -> Result<(), RuleError> {
        let r = &mut entry.current;
        let when = r.time();
        let effective = when.valid_at;
        let recorded = when.recorded_at;
        if r.origin != Origin::Explicit
            || r.validity != Validity::Active
            || !self.can_insert_fact(&r.meaning, effective)
            || until.is_some_and(|end| end <= effective)
        {
            return Err(RuleError::InvalidTransition);
        }
        if effective > self.current.time().valid_at {
            r.supersedes = Some(self.current.id);
            self.advance(effective, recorded);
            self.current = entry.current;
            entry.retention.protected |= self.retention.protected;
            self.retention = entry.retention;
            if let Some(end) = until {
                self.expire(end, recorded)?;
            }
            return Ok(());
        }
        // A repeated assertion can also arrive inside a previously closed
        // interval. Preserve what was visible before this source arrived.
        let mut end = until.ok_or(RuleError::InvalidTransition)?;
        if let Some(previous) = self.history.iter().find(|old| {
            old.validity == Validity::Superseded && old.time().visible(Some(effective), None)
        }) {
            end = end.min(
                previous
                    .time()
                    .invalid_at
                    .ok_or(RuleError::InvalidTransition)?,
            );
            self.shorten(previous.id, effective, recorded)?;
        }
        r.period = Some(Period {
            invalid_at: Some(end),
            expired_at: Some(recorded),
            ..when
        });
        r.validity = Validity::Superseded;
        self.history.push(entry.current);
        Ok(())
    }

    pub fn expire(
        &mut self,
        effective: Timestamp,
        recorded_at: Timestamp,
    ) -> Result<(), RuleError> {
        if effective < self.current.time().valid_at || self.current.validity == Validity::Revoked {
            return Err(RuleError::InvalidTransition);
        }
        self.advance(effective, recorded_at);
        self.current.validity = Validity::Revoked;
        self.current.replaced = true;
        Ok(())
    }

    /// Close a superseded interval earlier, retaining the endpoint that
    /// historical queries would have returned before this import.
    pub fn shorten(
        &mut self,
        revision: Id,
        end: Timestamp,
        recorded_at: Timestamp,
    ) -> Result<(), RuleError> {
        let r = self
            .history
            .iter_mut()
            .find(|r| r.id == revision)
            .ok_or(RuleError::StaleRevision)?;
        let mut period = r.time();
        if r.validity != Validity::Superseded
            || end <= period.valid_at
            || period.invalid_at.is_none_or(|old| end >= old)
            || period.expired_at.is_none_or(|at| recorded_at < at)
        {
            return Err(RuleError::InvalidTransition);
        }
        r.earlier_periods.push(period);
        period.invalid_at = Some(end);
        period.expired_at = Some(recorded_at);
        r.period = Some(period);
        Ok(())
    }

    /// The withdrawal is evidence for the new state only. Earlier answers
    /// must not cite the observation that eventually invalidated them.
    pub fn expire_by(
        &mut self,
        effective: Timestamp,
        recorded_at: Timestamp,
        reason: Evidence,
        replacement: bool,
    ) -> Result<(), RuleError> {
        if reason.relation != Relation::Qualifies {
            return Err(RuleError::InvalidTransition);
        }
        self.expire(effective, recorded_at)?;
        self.current.replaced = replacement;
        self.current.evidence.push(reason);
        Ok(())
    }

    pub fn change(&mut self, expected: Id, op: Change, at: Timestamp) -> Result<(), RuleError> {
        if self.current.id != expected {
            return Err(RuleError::StaleRevision);
        }
        match op {
            Change::Correct { meaning } => {
                meaning.validate()?;
                if self.current.validity == Validity::Revoked {
                    return Err(RuleError::InvalidTransition);
                }
                self.next(at);
                self.current.origin = Origin::Corrected;
                self.current.meaning = *meaning;
                // A new understanding has not acquired the old one's repetitions.
                let protected = self.retention.protected;
                self.retention = Retention::new(at, Significance::default());
                self.retention.protected = protected;
                self.current.validity = Validity::Active;
                self.current.confidence = 1.;
                // Preserve links to the basis of the correction without
                // claiming an earlier utterance endorsed the new wording.
                for e in &mut self.current.evidence {
                    e.relation = Relation::Qualifies;
                    e.mentions.clear();
                }
            }
            Change::Revoke if self.current.validity != Validity::Revoked => {
                self.next(at);
                self.current.validity = Validity::Revoked;
            }
            Change::Resume if self.current.validity == Validity::Revoked => {
                self.next(at);
                self.current.origin = Origin::Corrected;
                self.current.validity = Validity::Active;
                self.current.confidence = 1.;
            }
            Change::Protect { enabled } => self.retention.protected = enabled,
            _ => return Err(RuleError::InvalidTransition),
        }
        Ok(())
    }
    /// A deleted experience cannot leak through an old version or a quotation.
    pub fn remove_experience(&mut self, id: Id) -> bool {
        let mut changed = false;
        let mut lost_binding = false;
        let current = self.current.id;
        for revision in self.history.iter_mut().chain([&mut self.current]) {
            let n = revision.evidence.len();
            if revision
                .evidence
                .iter()
                .any(|e| e.experience == id && revision.identified_by == Some(e.observation))
            {
                revision.identified_by = None;
                lost_binding |= revision.id == current;
            }
            for binding in &mut revision.bindings {
                if revision
                    .evidence
                    .iter()
                    .any(|e| e.experience == id && binding.observation == Some(e.observation))
                {
                    binding.observation = None;
                    lost_binding |= revision.id == current;
                }
            }
            revision.evidence.retain(|e| e.experience != id);
            changed |= n != revision.evidence.len();
        }
        if changed {
            self.history.retain(|r| {
                r.origin == Origin::Corrected
                    || r.evidence.iter().any(|e| e.relation == Relation::Supports)
            });
            if lost_binding && self.current.validity == Validity::Active {
                self.current.validity = Validity::NeedsClarification;
            } else if self.current.validity != Validity::NeedsClarification {
                self.current.evaluate();
            }
        }
        changed
    }
    pub fn needs_source(&self) -> bool {
        if self.current.origin == Origin::Corrected {
            self.current.meaning.only_here && self.current.evidence.is_empty()
        } else {
            !self
                .current
                .evidence
                .iter()
                .any(|e| e.relation == Relation::Supports)
        }
    }

    /// Independent offline changes have no reliable wall-clock ordering.
    /// Keep both views and suspend default use until the owner resolves them.
    pub fn reconcile(&mut self, other: &Self) {
        self.retention.protected |= other.retention.protected;
        if self.current == other.current {
            return;
        }
        if self.current.validity == Validity::Revoked {
            return;
        }
        if other.current.validity == Validity::Revoked {
            let protected = self.retention.protected;
            *self = other.clone();
            self.retention.protected = protected;
            return;
        }
        // Renaming changes metadata without changing the semantic key. Two
        // independent owner decisions must not be collapsed as a repetition.
        if self.current.origin == other.current.origin
            && self.current.bindings == other.current.bindings
            && self.current.identified_by == other.current.identified_by
            && (self.current.bindings.is_empty()
                || self.current.meaning.claim == other.current.meaning.claim)
            && self.accepts_repetition(&other.current.meaning, other.current.origin)
        {
            for e in &other.current.evidence {
                self.observe(e.clone(), other.current.at, Significance::default());
            }
            if other.current.validity == Validity::NeedsClarification {
                self.current.validity = Validity::NeedsClarification
            }
            return;
        }
        if !self.history.iter().any(|old| old.id == other.current.id) {
            let mut branch = other.current.clone();
            branch.validity = Validity::NeedsClarification;
            self.history.push(branch);
        }
        self.current.validity = Validity::NeedsClarification;
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn support(experience: Id) -> Evidence {
        Evidence {
            mentions: vec![],
            recorded_at: None,
            experience,
            observation: Id::new_v4(),
            relation: Relation::Supports,
            qualification: None,
        }
    }

    fn initial() -> Knowledge {
        let meaning = Meaning {
            topic: "表达方式".into(),
            title: "先列比较表".into(),
            statement: "比较时以表格呈现".into(),
            scope: "比较方案".into(),
            only_here: false,
            conditions: vec![vec!["比较".into(), "对比".into()]],
            exceptions: vec!["口头".into(), "不要表格".into()],
            guidance: "先列比较表".into(),
            rationale: String::new(),
            claim: None,
        };
        Knowledge::propose(
            meaning,
            Origin::Inferred,
            support(Id::new_v4()),
            1,
            Default::default(),
        )
        .unwrap()
    }

    #[test]
    fn only_independent_evidence_adds_weight_and_can_be_lost() {
        let mut k = initial();
        let first = k.current.evidence[0].experience;
        let next = Id::new_v4();
        let strength = k.retention();
        assert!(k.observe(support(first), 2, Default::default()));
        assert_eq!(strength, k.retention());
        assert_eq!(k.support_count(), 1);
        assert!(!k.applies("比较方案"));
        let other = support(next);
        assert!(k.observe(other.clone(), 3, Default::default()));
        assert!(!k.observe(other, 4, Default::default()));
        assert!(k.applies("比较方案"));
        assert!(!k.applies("口头对比方案"));
        assert_eq!(k.retention().reinforced_at, 3);
        assert!(k.remove_experience(first));
        assert_eq!(k.current.validity, Validity::Candidate);
        assert!(k.remove_experience(next));
        assert!(k.needs_source());
    }

    #[test]
    fn declarations_corrections_and_revocation_beat_old_replays() {
        let mut k = initial();
        let instance = Id::new_v4();
        assert!(k.declare(support(instance), 2, Default::default()));
        assert!(k.protected());
        let previous = k.current.id;
        let before = k.clone();
        let mut meaning = k.current.meaning.clone();
        meaning.constrain("只有本次比较");
        k.change(
            previous,
            Change::Correct {
                meaning: Box::new(meaning),
            },
            3,
        )
        .unwrap();
        assert!(!k.applies("比较"));
        assert!(k.applies_in("比较", Some(instance)));
        assert_eq!(
            k.change(previous, Change::Revoke, 4),
            Err(RuleError::StaleRevision)
        );
        k.change(k.current.id, Change::Revoke, 4).unwrap();
        k.reconcile(&before);
        assert!(!k.declare(support(Id::new_v4()), 5, Default::default()));
        assert_eq!(k.current.validity, Validity::Revoked);
        assert_eq!(k.history.last().unwrap().validity, Validity::Superseded);
        k.validate().unwrap();
    }

    #[test]
    fn sync_consolidates_explicit_rules_without_losing_a_protection_or_exception() {
        let mut a = initial();
        let mut b = initial();
        a.declare(support(Id::new_v4()), 2, Default::default());
        b.declare(support(Id::new_v4()), 3, Default::default());
        b.current.meaning.guidance = "在比较表里列出各项".into();
        a.reconcile(&b);
        assert_eq!(a.support_count(), 4);
        assert!(a.applies("比较"));
        let before = a.retention();
        a.reconcile(&b);
        assert_eq!(a.retention(), before);

        b.current.meaning.exceptions.push("口头说明".into());
        a.reconcile(&b);
        assert_eq!(a.current.validity, Validity::NeedsClarification);
        a.change(a.current.id, Change::Protect { enabled: true }, 4)
            .unwrap();
        b.change(b.current.id, Change::Revoke, 5).unwrap();
        a.reconcile(&b);
        assert_eq!(a.current.validity, Validity::Revoked);
        assert!(a.retention().protected);
    }

    #[test]
    fn conflicting_edits_suspend_advice_even_after_a_source_disappears() {
        let mut k = initial();
        let id = k.current.evidence[0].experience;
        let mut b = k.clone();
        for (branch, scope) in [(&mut k, "CLI"), (&mut b, "UI")] {
            let mut m = branch.current.meaning.clone();
            m.constrain(scope);
            branch
                .change(
                    branch.current.id,
                    Change::Correct {
                        meaning: Box::new(m),
                    },
                    2,
                )
                .unwrap();
        }
        assert!(!b.applies("build notes"));
        k.reconcile(&b);
        k.remove_experience(id);
        assert_eq!(k.current.validity, Validity::NeedsClarification);
        assert!(!k.applies("CLI"));
        assert!(k.history.iter().any(|r| r.meaning.scope == "UI"));
    }
}
