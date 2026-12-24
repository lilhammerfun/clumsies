//! Per-answer retrieval decisions, independent of the wall clock or backend.
//! A limit is not a target. Every subquery shares the same monotonic origin.

use crate::{
    Id, RuleError, Timestamp,
    feedback::Response,
    knowledge::{Origin, Validity},
};
use serde::{Deserialize, Serialize};
use std::time::{Duration, Instant};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(try_from = "u32", into = "u32")]
pub struct Budget(u32);

impl TryFrom<u32> for Budget {
    type Error = RuleError;
    fn try_from(v: u32) -> Result<Self, Self::Error> {
        if v > 60_000 {
            return Err(RuleError::Invalid("budget outside 0–60000 ms"));
        }
        Ok(Self(v))
    }
}
impl From<Budget> for u32 {
    fn from(b: Budget) -> u32 {
        b.0
    }
}
impl Default for Budget {
    fn default() -> Self {
        Self(300)
    }
}

impl Budget {
    pub fn max_ms(self) -> u32 {
        self.0
    }
    pub fn plan(self, mode: Response, previous: Option<u32>) -> Allowance {
        let initial = self.0.min(40);
        let current = match mode {
            Response::Stop | Response::ApplyCorrection | Response::FixExecution => 0,
            Response::Expand => previous
                .unwrap_or(initial)
                .max(initial)
                .saturating_mul(3)
                .min(self.0),
            Response::Normal => initial,
        };
        Allowance {
            budget_ms: self.0,
            allowance_ms: current,
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub struct Allowance {
    pub budget_ms: u32,
    pub allowance_ms: u32,
}
impl Allowance {
    pub fn remaining(self, elapsed: Duration) -> Duration {
        Duration::from_millis(u64::from(self.allowance_ms.min(self.budget_ms)))
            .saturating_sub(elapsed)
    }
    pub fn remaining_since(self, start: Instant) -> Duration {
        self.remaining(start.elapsed())
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum StopReason {
    Sufficient,
    NoMatch,
    Deadline,
    Unavailable,
    Stopped,
    Correction,
    ExecutionError,
    NoConsent,
}
impl StopReason {
    pub fn skipped(mode: Response) -> Option<Self> {
        match mode {
            Response::Stop => Some(Self::Stopped),
            Response::ApplyCorrection => Some(Self::Correction),
            Response::FixExecution => Some(Self::ExecutionError),
            _ => None,
        }
    }
}

#[cfg_attr(feature = "schema", derive(schemars::JsonSchema))]
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, PartialOrd, Ord)]
#[serde(rename_all = "snake_case")]
pub enum Representation {
    Episode,
    Knowledge,
    Original,
}

#[cfg_attr(feature = "schema", derive(schemars::JsonSchema))]
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, PartialOrd, Ord)]
pub struct Reference {
    pub id: Id,
    pub revision: Id,
    pub form: Representation,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Hit {
    pub reference: Reference,
    /// One stored document can contain several semantic revisions. This key
    /// identifies the exact one selected for an as-of query on this device.
    #[serde(skip)]
    pub meaning_version: Option<Id>,
    /// Verified statement connecting a named participant to this project.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub via: Option<Reference>,
    pub text: String,
    pub origin: Option<Origin>,
    pub validity: Option<Validity>,
    pub scope: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub claim: Option<Box<crate::world::Claim>>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub period: Option<crate::knowledge::Period>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub observed_in: Option<crate::world::Entity>,
    /// Applicability must travel with the text, including when the host
    /// keeps a previous turn in its context window.
    #[serde(default)]
    pub conditions: Vec<Vec<String>>,
    #[serde(default)]
    pub only_here: bool,
    pub exceptions: Vec<String>,
    pub sources: Vec<Id>,
    pub historical: bool,
    pub verbatim: bool,
    pub actor: Option<crate::experience::Actor>,
    pub partial: bool,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Request {
    pub session: String,
    pub host: String,
    pub request_id: String,
    pub query: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub project: Option<crate::world::Entity>,
    /// Valid time and transaction time. Either requests historical evidence.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub as_of: Option<Timestamp>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub known_at: Option<Timestamp>,
    #[serde(default)]
    pub response_to: Option<Id>,
    #[serde(default)]
    pub goal: Option<Id>,
    #[serde(default)]
    pub historical: bool,
    #[serde(default)]
    pub quote: bool,
    #[serde(default)]
    pub target: Option<Id>,
    #[serde(default)]
    pub exclude: Vec<Id>,
}

impl Request {
    pub fn validate(&self) -> Result<(), RuleError> {
        if let Some(project) = &self.project {
            project.validate_project()?;
            if !project.aliases.is_empty() || project.anchor.is_some() {
                return Err(RuleError::Invalid("host project aliases"));
            }
        }
        if self.as_of.is_some_and(|v| v < 0) || self.known_at.is_some_and(|v| v < 0) {
            return Err(RuleError::Invalid("history time"));
        }
        if [&self.host, &self.session, &self.request_id]
            .iter()
            .any(|s| s.trim().is_empty() || s.len() > 512)
            || self.query.trim().is_empty()
            || self.query.len() > 65_536
            || self.exclude.len() > 128
        {
            return Err(RuleError::Invalid("recall request"));
        }
        Ok(())
    }
    pub fn wants_original(&self) -> bool {
        self.quote
            || crate::text::contains_any(
                &self.query.to_lowercase(),
                &[
                    "原话",
                    "原文",
                    "逐字",
                    "verbatim",
                    "exact words",
                    "quote me",
                ],
            )
    }
    pub fn has_snapshot(&self) -> bool {
        self.as_of.is_some() || self.known_at.is_some()
    }
    pub fn wants_history(&self) -> bool {
        self.historical
            || self.has_snapshot()
            || self.wants_original()
            || crate::text::contains_any(
                &self.query.to_lowercase(),
                &[
                    "当时",
                    "以前",
                    "最初",
                    "之前为什么",
                    "originally",
                    "back then",
                    "at that time",
                ],
            )
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Stage {
    pub name: String,
    pub elapsed_us: u64,
    pub count: usize,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Record {
    pub id: Id,
    pub session: Id,
    pub experience: Option<Id>,
    pub feedback: Option<Id>,
    pub action: Option<Id>,
    pub response: Response,
    pub previous: Option<Id>,
    pub allowance: Allowance,
    pub elapsed_us: u64,
    pub stages: Vec<Stage>,
    pub examined: Vec<Id>,
    pub offered: Vec<Reference>,
    /// None = not observed. Some([]) = host explicitly reported no adoption.
    pub used: Option<Vec<Reference>>,
    pub reason: StopReason,
    pub at: Timestamp,
}

impl Record {
    pub fn report_use(&mut self, used: &[Reference]) -> Result<(), RuleError> {
        if used.iter().any(|u| !self.offered.contains(u))
            || used.iter().collect::<std::collections::BTreeSet<_>>().len() != used.len()
        {
            return Err(RuleError::Invalid("adoption outside offered revisions"));
        }
        if let Some(old) = &self.used {
            if old != used {
                return Err(RuleError::InvalidTransition);
            }
        } else {
            self.used = Some(used.to_vec())
        }
        Ok(())
    }
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Outcome {
    pub record: Record,
    pub hits: Vec<Hit>,
    pub missing: Vec<String>,
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn budget_is_cumulative_and_early_stop_is_possible() {
        let b = Budget::default();
        assert_eq!(b.plan(Response::Normal, None).allowance_ms, 40);
        assert_eq!(b.plan(Response::Expand, Some(40)).allowance_ms, 120);
        let third = b.plan(Response::Expand, Some(120));
        assert_eq!(third.allowance_ms, 300);
        assert_eq!(
            third.remaining(Duration::from_millis(180)),
            Duration::from_millis(120)
        );
        assert!(third.remaining(Duration::from_millis(301)).is_zero());
        assert_eq!(b.plan(Response::Normal, Some(300)).allowance_ms, 40);
        assert_eq!(b.plan(Response::Stop, None).allowance_ms, 0);
        assert!(serde_json::from_str::<Budget>("60001").is_err());
    }
}
