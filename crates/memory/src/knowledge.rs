//! The semantic memory aggregate owns validity, revisions and evidence.
//! An interpretation can be corrected without rewriting the observation.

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
}

impl Meaning {
    pub fn validate(&self) -> Result<(), RuleError> {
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
        // The scope is part of the assertion. Similar words across unrelated
        // tasks do not corroborate each other.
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
        format!(
            "{} {} {} {} {} {}",
            self.topic, self.title, self.statement, self.scope, self.guidance, self.rationale
        )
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
    pub experience: Id,
    pub observation: Id,
    pub relation: Relation,
    #[serde(default)]
    pub qualification: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub struct Revision {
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
        {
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
    Correct { meaning: Meaning },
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
    pub fn history(&self) -> &[Revision] {
        &self.history
    }
    pub fn retention(&self) -> Retention {
        self.retention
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
            if r.id.is_nil()
                || r.at < 0
                || r.evidence
                    .iter()
                    .any(|e| e.experience.is_nil() || e.observation.is_nil())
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
        let mut prior = self.current.clone();
        self.current.supersedes = Some(prior.id);
        self.current.id = Id::new_v4();
        self.current.at = at;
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
        if self.history.iter().any(|r| r.evidence.contains(&e)) {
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
            || (origin == Origin::Explicit
                && self.current.origin == Origin::Explicit
                && prior.statement == meaning.statement
                && prior.scope == meaning.scope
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
            || self.current.evidence.contains(&e)
        {
            return false;
        }
        if !self.current.origin.is_explicit() {
            self.next(at);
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
        self.next(at);
        self.current.origin = Origin::Explicit;
        self.current.validity = Validity::Active;
        self.current.evidence = vec![e];
        self.current.evaluate();
        let protected = self.retention.protected;
        self.retention = Retention::new(at, signal);
        self.retention.protected = protected;
        true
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
                self.current.meaning = meaning;
                self.current.validity = Validity::Active;
                self.current.confidence = 1.;
                // Preserve links to the basis of the correction without
                // claiming an earlier utterance endorsed the new wording.
                for e in &mut self.current.evidence {
                    e.relation = Relation::Qualifies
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
        for revision in self.history.iter_mut().chain([&mut self.current]) {
            let n = revision.evidence.len();
            revision.evidence.retain(|e| e.experience != id);
            changed |= n != revision.evidence.len();
        }
        if changed {
            self.history
                .retain(|r| r.origin == Origin::Corrected || !r.evidence.is_empty());
            if self.current.validity != Validity::NeedsClarification {
                self.current.evaluate();
            }
        }
        changed
    }
    pub fn needs_source(&self) -> bool {
        self.current.evidence.is_empty()
            && (self.current.origin != Origin::Corrected || self.current.meaning.only_here)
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
        if self.current.origin == other.current.origin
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
        k.change(previous, Change::Correct { meaning }, 3).unwrap();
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
                .change(branch.current.id, Change::Correct { meaning: m }, 2)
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
