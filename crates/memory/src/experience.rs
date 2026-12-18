//! Source identity and episodic facts. The original is a separately
//! retained resource, not the text of a machine-generated summary.

use crate::{
    Id, RuleError, Timestamp,
    feedback::{self, Assessment, Feedback, Response},
    retention::{Retention, Significance},
    stable_id, text,
};
use serde::{Deserialize, Serialize};

pub const MAX_SOURCE_BYTES: usize = 512 * 1024;

#[cfg_attr(feature = "schema", derive(schemars::JsonSchema))]
#[derive(Debug, Clone, Copy, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "snake_case")]
pub enum Actor {
    User,
    Assistant,
    Tool,
    Result,
    Expectation,
}

impl Actor {
    pub fn is_action(self) -> bool {
        matches!(self, Self::Assistant | Self::Tool)
    }
}

/// Identity belongs to the upstream event, not the importing installation.
#[cfg_attr(feature = "schema", derive(schemars::JsonSchema))]
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
#[serde(deny_unknown_fields)]
pub struct Source {
    pub host: String,
    pub session: String,
    pub event: String,
}

impl Source {
    pub fn validate(&self) -> Result<(), RuleError> {
        for v in [&self.host, &self.session, &self.event] {
            if v.trim().is_empty() || v.len() > 512 || v.chars().any(char::is_control) {
                return Err(RuleError::Invalid("source identity"));
            }
        }
        Ok(())
    }
    pub fn id(&self) -> Id {
        stable_id("event", &[&self.host, &self.session, &self.event])
    }
    pub fn session_id(&self) -> Id {
        stable_id("session", &[&self.host, &self.session])
    }
    pub fn experience_id(&self) -> Id {
        stable_id("experience", &[&self.host, &self.session, &self.event])
    }
}
pub fn original_id(event: Id) -> Id {
    stable_id("original", &[&event.to_string()])
}
pub fn episode_id(experience: Id) -> Id {
    stable_id("episode", &[&experience.to_string()])
}

/// Events coming from a host. An absent response target can be inferred
/// only inside this session, before choosing an experience.
#[cfg_attr(feature = "schema", derive(schemars::JsonSchema))]
#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct ObservationInput {
    pub source: Source,
    /// Supplied by the host, distinct from entities named in the message.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub project: Option<crate::world::Entity>,
    pub actor: Actor,
    pub text: String,
    #[serde(default)]
    pub occurred_at: Option<Timestamp>,
    #[serde(default)]
    pub response_to: Option<Id>,
    #[serde(default)]
    pub experience: Option<Id>,
    #[serde(default)]
    pub recall_id: Option<Id>,
    #[serde(default)]
    pub partial: bool,
}

impl ObservationInput {
    pub fn validate(&self, now: Timestamp) -> Result<(), RuleError> {
        self.source.validate()?;
        if let Some(project) = &self.project {
            project.validate_project()?;
            if !project.aliases.is_empty() || project.anchor.is_some() {
                return Err(RuleError::Invalid("host project aliases"));
            }
        }
        if self.text.trim().is_empty() || self.text.len() > MAX_SOURCE_BYTES {
            return Err(RuleError::Invalid("observation size"));
        }
        if self
            .occurred_at
            .is_some_and(|at| at < 0 || at > now.saturating_add(300_000))
        {
            return Err(RuleError::Invalid("event timestamp"));
        }
        if self.response_to == Some(self.source.id()) {
            return Err(RuleError::InvalidTarget);
        }
        Ok(())
    }
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct Experience {
    pub host: String,
    pub session: Id,
    pub first_event: Id,
    pub goal: String,
    pub started_at: Timestamp,
    pub protected: bool,
}

impl Experience {
    pub fn from_event(input: &ObservationInput, at: Timestamp) -> Self {
        Self {
            host: input.source.host.clone(),
            session: input.source.session_id(),
            first_event: input.source.id(),
            goal: if input.actor == Actor::User {
                text::short(&input.text, 128)
            } else {
                String::from("目标未知")
            },
            started_at: at,
            protected: false,
        }
    }
}

/// This is what the source retained. Device-local absence (for example,
/// because original sync is off) is computed separately at read time.
#[derive(Debug, Clone, Copy, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "snake_case")]
pub enum Coverage {
    Full,
    Partial,
    NotCollected,
    Discarded,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct Observation {
    pub experience: Id,
    pub actor: Actor,
    pub source: Source,
    pub occurred_at: Option<Timestamp>,
    pub seen_at: Timestamp,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub observed_in: Option<crate::world::Entity>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub mentions: Vec<crate::world::Entity>,
    /// An ambiguous reference was observed. A later clarification can
    /// re-read the retained message without editing this observation.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub ambiguous: bool,
    pub response_to: Option<Id>,
    pub recall_id: Option<Id>,
    pub coverage: Coverage,
    pub feedback: Vec<Feedback>,
    /// An objection recognized only after the original decision cannot
    /// retroactively broaden the search, even on another device.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub late_rejection: bool,
    #[serde(default)]
    pub surprise: Option<u8>,
    #[serde(default)]
    pub consequence: Option<u8>,
}

impl Observation {
    pub(crate) fn valid_response(&self) -> bool {
        !self.late_rejection
            || self.actor == Actor::User
                && feedback::response(&self.feedback, self.response_to) == Response::Expand
                && self.response_to.is_some_and(|action| {
                    self.feedback
                        .iter()
                        .any(|f| f.judge == feedback::Judge::SystemOne && f.rejects_action(action))
                })
    }

    pub fn response(&self) -> Response {
        match feedback::response(&self.feedback, self.response_to) {
            Response::Expand if self.late_rejection => Response::Normal,
            response => response,
        }
    }

    pub fn significance(&self) -> Significance {
        Significance {
            emotion: self
                .feedback
                .iter()
                .map(|f| f.intensity)
                .max()
                .filter(|x| *x != 0),
            explicit_feedback: self
                .feedback
                .iter()
                .map(|f| match f.assessment {
                    Assessment::Rejected
                    | Assessment::Stop
                    | Assessment::Correction
                    | Assessment::ExecutionError => 95,
                    Assessment::Accepted => 65,
                    _ => 0,
                })
                .max()
                .filter(|x| *x != 0),
            surprise: self.surprise,
            consequence: self.consequence,
            independent_repetition: None,
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct Original {
    pub observation: Id,
    pub experience: Id,
    pub text: String,
}

impl Original {
    pub fn quotation(&self) -> String {
        self.text.chars().take(1800).collect()
    }
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub struct Episode {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub observed_in: Option<crate::world::Entity>,
    #[serde(default)]
    pub mixed_projects: bool,
    pub experience: Id,
    pub goal: String,
    pub action: Option<String>,
    pub outcome: Option<String>,
    pub feedback: Option<String>,
    pub sources: Vec<Id>,
    pub retention: Retention,
}

impl Episode {
    pub fn start(experience: Id, goal: &str, at: Timestamp, significance: Significance) -> Self {
        Self {
            experience,
            goal: goal.into(),
            observed_in: None,
            mixed_projects: false,
            action: None,
            outcome: None,
            feedback: None,
            sources: vec![],
            retention: Retention::new(at, significance),
        }
    }
    pub fn append(&mut self, event: &Observation, text: &str) {
        if event.experience != self.experience || self.sources.contains(&event.source.id()) {
            return;
        }
        if self.sources.is_empty() {
            self.observed_in.clone_from(&event.observed_in);
        } else if event.actor == Actor::User
            && event.observed_in.is_some()
            && self.observed_in.as_ref().map(|p| p.id())
                != event.observed_in.as_ref().map(|p| p.id())
        {
            self.mixed_projects = true;
        }
        if !self.sources.is_empty() && event.actor == Actor::User {
            self.feedback = Some(text::short(text, 144));
        }
        let salient = event.significance();
        match event.actor {
            Actor::Assistant | Actor::Tool => self.action = Some(text::short(text, 180)),
            Actor::Result => self.outcome = Some(text::short(text, 144)),
            Actor::User | Actor::Expectation => {}
        }
        // Attention within the same episode can change salience but never
        // increases the number of independent experiences or the half-life.
        if let Some(s) = salient.score() {
            self.retention.strength = self.retention.strength.max(s)
        }
        self.sources.push(event.source.id());
    }
    pub fn summary(&self) -> String {
        let mut out = self.goal.clone();
        for (label, body) in [
            ("行动", &self.action),
            ("结果", &self.outcome),
            ("反馈", &self.feedback),
        ] {
            if let Some(v) = body {
                out.push_str(&format!("\n{label} · {v}"))
            }
        }
        out
    }
}
