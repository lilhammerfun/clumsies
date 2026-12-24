//! Versioned records and the relations which can be rebuilt from them.
//! The graph never owns a second copy of the source of truth.

use crate::{
    Id, RuleError, Timestamp,
    experience::{self, Coverage, Episode, Experience, Observation, Original},
    knowledge::{Knowledge, Relation, Validity},
};
use serde::{Deserialize, Serialize};

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Kind {
    Experience,
    Observation,
    Original,
    Episode,
    Knowledge,
}

impl Kind {
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Experience => "experience",
            Self::Observation => "observation",
            Self::Original => "original",
            Self::Episode => "episode",
            Self::Knowledge => "knowledge",
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
#[serde(
    tag = "kind",
    content = "data",
    rename_all = "snake_case",
    deny_unknown_fields
)]
pub enum Fact {
    Experience(Experience),
    Observation(Observation),
    Original(Original),
    Episode(Episode),
    Knowledge(Knowledge),
    Tombstone { removed: Kind, parent: Option<Id> },
}

impl Fact {
    pub fn kind(&self) -> Kind {
        match self {
            Self::Experience(_) => Kind::Experience,
            Self::Observation(_) => Kind::Observation,
            Self::Original(_) => Kind::Original,
            Self::Episode(_) => Kind::Episode,
            Self::Knowledge(_) => Kind::Knowledge,
            Self::Tombstone { removed, .. } => *removed,
        }
    }
    pub fn parent(&self) -> Option<Id> {
        match self {
            Self::Observation(v) => Some(v.experience),
            Self::Original(v) => Some(v.experience),
            Self::Episode(v) => Some(v.experience),
            Self::Tombstone { parent, .. } => *parent,
            _ => None,
        }
    }
    pub fn deleted(&self) -> bool {
        matches!(self, Self::Tombstone { .. })
    }
    pub fn revoked(&self) -> bool {
        matches!(self,Self::Knowledge(k) if k.current().validity==Validity::Revoked)
    }
    pub fn index_text(&self) -> String {
        match self {
            Self::Knowledge(k) if !self.revoked() => k.current().meaning.index_text(),
            Self::Episode(e) => e.summary(),
            Self::Experience(e) => e.goal.clone(),
            _ => String::new(),
        }
    }
    pub fn edges(&self) -> Vec<(&'static str, Id)> {
        let mut edges = Vec::new();
        match self {
            Self::Experience(e) => edges.push(("started_with", e.first_event)),
            Self::Observation(o) => {
                edges.push(("part_of", o.experience));
                if let Some(id) = o.response_to {
                    edges.push(("responds_to", id))
                }
                for f in &o.feedback {
                    if let Some(id) = f.action {
                        edges.push(("evaluates", id))
                    }
                }
            }
            Self::Episode(e) => {
                edges.push(("summarizes", e.experience));
                edges.extend(e.sources.iter().map(|id| ("cites", *id)));
            }
            Self::Original(o) => edges.push(("original_of", o.observation)),
            Self::Knowledge(k) => {
                for prior in k.history() {
                    for e in &prior.evidence {
                        edges.push(("previous_source", e.observation));
                        edges.push(("previous_experience", e.experience));
                    }
                }
                for e in &k.current().evidence {
                    edges.push((
                        match e.relation {
                            Relation::Supports => "supported_by",
                            Relation::Contradicts => "contradicted_by",
                            Relation::Qualifies => "qualified_by",
                        },
                        e.observation,
                    ));
                    edges.push(("in_experience", e.experience));
                }
            }
            Self::Tombstone { .. } => {}
        }
        edges.sort_unstable();
        edges.dedup();
        edges
    }
}

/// Version is an opaque compare-and-swap token for the whole aggregate.
/// A semantic revision may retain its identity when only strength changes.
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
#[serde(deny_unknown_fields)]
pub struct Document {
    pub id: Id,
    pub version: Id,
    pub changed_at: Timestamp,
    pub fact: Fact,
}
impl Document {
    pub fn new(id: Id, fact: Fact, at: Timestamp) -> Self {
        Self {
            id,
            version: Id::new_v4(),
            changed_at: at,
            fact,
        }
    }
    pub fn tombstone(&self, at: Timestamp) -> Self {
        Self::new(
            self.id,
            Fact::Tombstone {
                removed: self.fact.kind(),
                parent: self.fact.parent(),
            },
            at,
        )
    }
    pub fn validate(&self) -> Result<(), RuleError> {
        if self.id.is_nil()
            || self.version.is_nil()
            || self.changed_at < 0
            || self.fact.parent() == Some(self.id)
        {
            return Err(RuleError::Invalid("record identity"));
        }
        match &self.fact {
            Fact::Knowledge(k) => k.validate()?,
            Fact::Experience(e) => {
                if e.goal.trim().is_empty() || e.goal.len() > 2048 || e.host.len() > 512 {
                    return Err(RuleError::Invalid("experience"));
                }
            }
            Fact::Observation(o) => {
                o.source.validate()?;
                if let Some(project) = &o.observed_in {
                    project.validate_project()?;
                }
                if o.mentions.len() > 32 {
                    return Err(RuleError::Invalid("observation entities"));
                }
                for entity in &o.mentions {
                    if entity.kind == "project" {
                        entity.validate_project()?;
                    } else {
                        entity.validate()?;
                    }
                }
                if o.source.id() != self.id
                    || o.feedback.len() > 64
                    || !o.valid_response()
                    || o.response_to == Some(self.id)
                    || o.feedback
                        .iter()
                        .any(|f| f.action == Some(self.id) || f.start >= f.end || f.intensity > 100)
                {
                    return Err(RuleError::Invalid("observation"));
                }
            }
            Fact::Episode(e) => {
                e.retention.verify()?;
                if let Some(place) = &e.observed_in {
                    place.validate_project()?;
                }
                if experience::episode_id(e.experience) != self.id
                    || e.summary().len() > 8192
                    || e.sources.len() > 16384
                {
                    return Err(RuleError::Invalid("episode"));
                }
            }
            Fact::Original(o) => {
                if experience::original_id(o.observation) != self.id
                    || o.text.is_empty()
                    || o.text.len() > experience::MAX_SOURCE_BYTES
                {
                    return Err(RuleError::Invalid("original"));
                }
            }
            Fact::Tombstone { .. } => {}
        }
        Ok(())
    }
    /// Include the basis of prior revisions when invalidating deleted evidence.
    pub fn source_experiences(&self) -> Vec<Id> {
        let mut ids: Vec<_> = self.fact.parent().into_iter().collect();
        if let Fact::Knowledge(k) = &self.fact {
            for revision in k.history().iter().chain([k.current()]) {
                ids.extend(revision.evidence.iter().map(|source| source.experience));
            }
        }
        ids.sort_unstable();
        ids.dedup();
        ids
    }

    /// Removing a source only affects assertions based on that source. This
    /// rule runs identically on offline clients and on the cloud.
    pub fn forget_experience(&self, id: Id, at: Timestamp) -> Option<Self> {
        if self.fact.deleted() {
            return None;
        }
        if self.fact.parent() == Some(id)
            || (self.id == id && matches!(self.fact, Fact::Experience(_)))
        {
            return Some(self.tombstone(at));
        }
        let Fact::Knowledge(mut k) = self.fact.clone() else {
            return None;
        };
        if !k.remove_experience(id) {
            return None;
        }
        if k.needs_source() {
            return Some(self.tombstone(at));
        }
        Some(Self::new(self.id, Fact::Knowledge(k), at))
    }
    pub fn same_object(&self, other: &Self) -> bool {
        self.id == other.id
            && self.fact.kind() == other.fact.kind()
            && self.fact.parent() == other.fact.parent()
    }
    /// Join only independent or concurrent modifications. Superseded ancestors
    /// must be discarded via the synchronization cursor before calling this.
    pub fn reconcile(&self, local: &Self, at: Timestamp) -> Result<Self, RuleError> {
        if !self.same_object(local) {
            return Err(RuleError::Invalid("record type or parent"));
        }
        if self.version == local.version || self.fact.deleted() {
            return Ok(self.clone());
        }
        if local.fact.deleted() {
            return Ok(local.clone());
        }
        let mut merged = self.fact.clone();
        match (&mut merged, &local.fact) {
            (Fact::Knowledge(a), Fact::Knowledge(b)) => a.reconcile(b),
            (Fact::Experience(a), Fact::Experience(b)) => a.protected |= b.protected,
            (Fact::Observation(a), Fact::Observation(b)) => {
                if b.coverage == Coverage::Discarded {
                    a.coverage = Coverage::Discarded
                }
                if a.feedback.is_empty() && a.response_to == b.response_to {
                    a.feedback = b.feedback.clone();
                    a.late_rejection = b.late_rejection;
                    a.surprise = a.surprise.or(b.surprise);
                    a.consequence = a.consequence.or(b.consequence);
                }
            }
            (Fact::Episode(a), Fact::Episode(b)) => {
                a.mixed_projects |= b.mixed_projects || a.observed_in != b.observed_in;
                for id in &b.sources {
                    if !a.sources.contains(id) {
                        a.sources.push(*id)
                    }
                }
                if a.outcome.is_none() {
                    a.outcome = b.outcome.clone()
                }
                if a.action.is_none() {
                    a.action = b.action.clone()
                }
                if a.feedback.is_none() {
                    a.feedback = b.feedback.clone()
                }
                a.retention.protected |= b.retention.protected;
            }
            _ => {}
        }
        if merged == self.fact {
            Ok(self.clone())
        } else if merged == local.fact {
            Ok(local.clone())
        } else {
            Ok(Self::new(self.id, merged, at))
        }
    }
}
