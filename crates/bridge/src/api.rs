//! Named operations shared by all local transports. Agent adapters expose
//! only the host subset; codes and tokens have no Debug implementation.
use super::{library::Query, settings::Settings};
use clumsies_memory::{
    Id,
    experience::ObservationInput,
    knowledge::{Change, Meaning, Relation},
    recall::{Reference, Request},
    sync::{EmailRequest, EmailVerification, Provider},
};
use serde::{Deserialize, Serialize};

#[derive(Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Envelope {
    #[serde(default)]
    pub library: Option<Id>,
    pub command: Command,
}

#[derive(Serialize, Deserialize)]
#[serde(
    tag = "op",
    content = "args",
    rename_all = "snake_case",
    deny_unknown_fields
)]
pub enum Command {
    Status,
    LoginMethods,
    SendEmail(EmailRequest),
    VerifyEmail(EmailVerification),
    BrowserLogin {
        provider: Provider,
    },
    CancelLogin {
        id: Id,
    },
    CompleteLogin {
        id: Id,
    },
    Logout,
    Shutdown,
    Configure(Settings),
    CheckModel(ModelSource),
    ConnectModel {
        ticket: Id,
        include_history: bool,
    },
    DisconnectModel {
        version: Id,
    },
    RetryExtraction {
        version: Id,
    },
    PreviewHistory,
    ProcessHistory {
        snapshot: Id,
    },
    Sync,
    Rebuild,
    GraphOverview,
    GraphSearch(Query),
    GraphNeighbors {
        focus: super::library::GraphTarget,
        #[serde(default)]
        offset: u32,
    },
    Query(Query),
    Entities {
        #[serde(default)]
        text: String,
        #[serde(default)]
        offset: u32,
    },
    EntityMemories {
        id: Id,
        #[serde(default)]
        offset: u32,
    },
    ResolveIdentity(IdentityEdit),
    Detail {
        id: Id,
        #[serde(default)]
        offset: u32,
    },
    Source(SourceRequest),
    Provided {
        recall: Id,
    },
    Change {
        id: Id,
        version: Id,
        change: Box<Change>,
    },
    Protect {
        id: Id,
        version: Id,
        enabled: bool,
    },
    Delete {
        id: Id,
        version: Id,
    },
    ReleaseOriginals {
        id: Id,
        version: Id,
    },
    Capacity {
        id: Id,
        version: Id,
        #[serde(default)]
        cue: Option<String>,
    },
    /// Human-initiated source import is independent of host grants.
    Import(Vec<ObservationInput>),
    Host(Box<HostCommand>),
}

#[derive(Serialize, Deserialize)]
#[serde(tag = "source", rename_all = "snake_case", deny_unknown_fields)]
pub enum ModelSource {
    Environment,
    Saved,
    /// Test a different model on the same stored connection. The caller cannot
    /// supply a URL or obtain the stored key.
    SavedModel {
        credential: Id,
        model: String,
    },
    Manual {
        url: String,
        model: String,
        api_key: String,
        /// The user confirmed this exact private IP origin before testing over HTTP.
        #[serde(default, skip_serializing_if = "Option::is_none")]
        private_http_origin: Option<String>,
    },
}

/// The owner selects the exact statement versions being reassigned.
/// Agent tools cannot directly join or split library objects.
#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct IdentityEdit {
    pub from: Id,
    pub action: IdentityAction,
    pub statements: Vec<StatementVersion>,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(deny_unknown_fields, tag = "op", rename_all = "snake_case")]
pub enum IdentityAction {
    Split,
    Merge {
        into: Id,
    },
    Rename {
        name: String,
        #[serde(default)]
        kind: Option<String>,
    },
    Undo,
}

#[derive(Clone, Copy, Debug, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct StatementVersion {
    pub id: Id,
    pub version: Id,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct IdentityResult {
    pub node: Id,
    pub statements: Vec<StatementVersion>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct SourceRequest {
    pub event: Id,
    pub version: Option<Id>,
    #[serde(default)]
    pub offset: u32,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(
    tag = "op",
    content = "args",
    rename_all = "snake_case",
    deny_unknown_fields
)]
pub enum HostCommand {
    Observe(ObservationInput),
    /// One user message with a stable upstream key. Observation and recall
    /// are authorized independently.
    Prompt(ObservationInput),
    /// Only live host submissions can establish reusable model context.
    HookPrompt(ObservationInput),
    /// Tool status, replies and interrupts belong to a recorded user prompt.
    HookFollowUp {
        input: ObservationInput,
        prompt: Option<Id>,
    },
    /// A successful write to hook stdout, not evidence of model adoption.
    ContextWritten {
        host: String,
        session: String,
        recall: Id,
    },
    ResetContext {
        host: String,
        session: String,
    },
    Recall(Request),
    Adopt {
        host: String,
        session: String,
        recall: Id,
        used: Vec<Reference>,
    },
    Learn {
        host: String,
        proposal: Box<Proposal>,
    },
}
impl HostCommand {
    pub fn host(&self) -> &str {
        match self {
            Self::Observe(input)
            | Self::Prompt(input)
            | Self::HookPrompt(input)
            | Self::HookFollowUp { input, .. } => &input.source.host,
            Self::Recall(input) => &input.host,
            Self::Adopt { host, .. }
            | Self::Learn { host, .. }
            | Self::ContextWritten { host, .. }
            | Self::ResetContext { host, .. } => host,
        }
    }
}

/// Machine suggestions are non-authoritative and cannot change owner controls.
#[cfg_attr(feature = "schema", derive(schemars::JsonSchema))]
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Proposal {
    pub sources: Vec<Id>,
    pub meaning: Meaning,
    #[serde(default)]
    pub principle: bool,
    pub relation: Relation,
    pub qualification: Option<String>,
    pub existing: Option<Id>,
    pub version: Option<Id>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct PromptResult {
    pub observation: Option<super::library::Receipt>,
    pub recall: Option<clumsies_memory::recall::Outcome>,
    /// Verified again this turn. The hook can reference the previous text.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub reuse: Vec<Reference>,
}

/// Message strings are safe to present in the local client. Neither raw
/// sources nor driver errors containing private values cross on failures.
#[derive(Debug, Clone, Serialize, Deserialize, thiserror::Error)]
#[error("{message}")]
pub struct Problem {
    pub code: String,
    pub message: String,
}
impl Problem {
    pub fn new(code: &str, message: impl Into<String>) -> Self {
        Self {
            code: code.to_owned(),
            message: message.into(),
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct BrowserChallenge {
    pub id: Id,
    pub url: String,
}
