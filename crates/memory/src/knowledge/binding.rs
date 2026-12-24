//! A binding correction changes which object a statement concerns. Its
//! observation, wording, independent support and effective date stay intact.
use super::{Evidence, Id, Knowledge, Relation, Revision, RuleError, Timestamp, Validity};
use crate::world::{Entity, ProjectScope, name_key};
use serde::{Deserialize, Serialize};

#[derive(Clone, Debug, Serialize, Deserialize, PartialEq, Eq)]
#[serde(deny_unknown_fields)]
pub struct Binding {
    pub previous: Id,
    pub from: Id,
    pub to: Id,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub former_names: Vec<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub observation: Option<Id>,
}

impl Revision {
    pub fn identification_sources(&self) -> impl Iterator<Item = Id> {
        self.identified_by
            .into_iter()
            .chain(self.bindings.iter().filter_map(|b| b.observation))
    }

    pub fn participant(&self, id: Id) -> Option<&Entity> {
        let claim = self.meaning.claim.as_ref()?;
        claim
            .entities()
            .find(|(role, object)| *role != "observed_in" && object.id() == id)
            .map(|(_, object)| object)
    }

    pub fn offered_text(&self, historical: bool) -> String {
        let mut text = self.meaning.offered_text(historical);
        for binding in &self.bindings {
            if let Some(id) = binding.observation
                && let Some(note) = self
                    .evidence
                    .iter()
                    .find(|e| e.observation == id && e.relation == Relation::Qualifies)
                    .and_then(|e| e.qualification.as_ref())
            {
                text.push('\n');
                text.push_str(note);
            }
            if let Some(object) = self.participant(binding.to)
                && let Some(before) = binding
                    .former_names
                    .iter()
                    .find(|n| text.contains(n.as_str()))
            {
                text.push_str(&format!("\n此处的“{before}”指“{}”。", object.name));
            }
        }
        text
    }

    pub(super) fn validate_binding(&self) -> Result<(), RuleError> {
        if self.identification_sources().any(|id| {
            !self
                .evidence
                .iter()
                .any(|e| e.observation == id && e.relation == Relation::Qualifies)
        }) {
            return Err(RuleError::Invalid("identity binding"));
        }
        let mut revised = std::collections::BTreeSet::new();
        for binding in &self.bindings {
            if binding.from.is_nil()
                || binding.previous.is_nil()
                || binding.previous == self.id
                || self.participant(binding.to).is_none()
                || !revised.insert(binding.to)
                || self.supersedes.is_none()
                || binding.former_names.len() > 12
                || binding
                    .former_names
                    .iter()
                    .any(|n| n.trim().is_empty() || n.len() > 256)
            {
                return Err(RuleError::Invalid("identity binding"));
            }
        }
        Ok(())
    }
}

impl Knowledge {
    pub fn identify(&mut self, reason: Evidence, at: Timestamp) -> Result<(), RuleError> {
        if reason.relation != Relation::Qualifies {
            return Err(RuleError::InvalidTarget);
        }
        let id = reason.observation;
        if self.observe(reason, at, Default::default()) && self.support_count() == 1 {
            self.current.identified_by = Some(id);
        }
        Ok(())
    }

    pub fn rebind(
        &mut self,
        from: Id,
        replacement: &Entity,
        reason: Option<Evidence>,
        at: Timestamp,
    ) -> Result<(), RuleError> {
        let prior = &self.current;
        let original = prior.participant(from).ok_or(RuleError::InvalidTarget)?;
        let to = replacement.id();
        if prior.validity != Validity::Active
            || prior.time().recorded_at > at
            || original.identity.is_some()
            || replacement.identity.is_some()
            || original.name == "本人"
            || replacement.name == "本人"
            || matches!(
                original.kind.as_str(),
                "alias" | "activity" | "format" | "date"
            )
            || matches!(
                replacement.kind.as_str(),
                "alias" | "activity" | "format" | "date"
            )
            || (from != to && prior.participant(to).is_some())
            || reason
                .as_ref()
                .is_some_and(|r| r.relation != Relation::Qualifies)
        {
            return Err(RuleError::InvalidTransition);
        }
        let mut claim = prior
            .meaning
            .claim
            .clone()
            .ok_or(RuleError::InvalidTarget)?;
        if claim.is_instruction() && from != to {
            return Err(RuleError::InvalidTransition);
        }
        let replace = |object: &mut Entity| {
            if object.id() == from {
                let aliases = std::mem::take(&mut object.aliases);
                *object = replacement.clone();
                object.aliases = aliases;
            }
        };
        for p in &mut claim.participants {
            replace(&mut p.entity);
        }
        if let ProjectScope::Projects { projects } = &mut claim.application {
            for p in projects {
                replace(p);
            }
        }
        claim.validate()?;
        let mut bindings = prior.bindings.clone();
        let earlier = bindings.iter().find(|b| b.to == from);
        let mut former_names = earlier.map(|b| b.former_names.clone()).unwrap_or_default();
        // A later display change does not supersede the user's explanation
        // of which namesake was meant.
        let observation = reason
            .as_ref()
            .map(|e| e.observation)
            .or_else(|| earlier.filter(|_| from == to).and_then(|b| b.observation));
        bindings.retain(|b| b.to != from);
        let identified_by = prior.identified_by;
        former_names.retain(|n| name_key(n) != name_key(&replacement.name));
        if name_key(&original.name) != name_key(&replacement.name) {
            former_names.push(original.name.clone());
        }
        if former_names.len() > 12 {
            return Err(RuleError::Invalid("entity or aliases"));
        }
        bindings.push(Binding {
            previous: prior.id,
            from,
            to,
            former_names,
            observation,
        });
        self.advance(prior.time().valid_at, at);
        self.current.meaning.claim = Some(claim);
        self.current.bindings = bindings;
        self.current.identified_by = identified_by;
        if let Some(e) = reason {
            self.current.evidence.push(e);
        }
        self.validate()
    }

    /// Only the latest attribution can be undone. An intervening content
    /// correction or withdrawal must never be overwritten by this operation.
    pub fn undo_binding(&mut self, current: Id, at: Timestamp) -> Result<Id, RuleError> {
        let revision = &self.current;
        let binding = revision
            .bindings
            .last()
            .filter(|b| b.to == current && revision.validity == Validity::Active)
            .ok_or(RuleError::InvalidTransition)?;
        let before = self
            .history
            .iter()
            .find(|r| r.id == binding.previous && r.participant(binding.from).is_some())
            .ok_or(RuleError::SourceUnavailable)?;
        let from = binding.from;
        let cause = binding.observation.filter(|id| {
            !before
                .identification_sources()
                .any(|previous| previous == *id)
        });
        let claim = before.meaning.claim.clone();
        let restored = before.bindings.clone();
        let identified_by = before.identified_by;
        self.advance(revision.time().valid_at, at);
        self.current.identified_by = identified_by;
        self.current.meaning.claim = claim;
        self.current.bindings = restored;
        self.current
            .evidence
            .retain(|e| e.relation != Relation::Qualifies || Some(e.observation) != cause);
        self.validate()?;
        Ok(from)
    }
}
