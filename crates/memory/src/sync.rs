//! Cloud protocol. The authenticated account is intentionally absent from
//! change payloads. Cursor order is allocated independently for every owner.
use crate::{Id, RuleError, Timestamp, record::Document};
use serde::{Deserialize, Serialize};

pub const PAGE_SIZE: usize = 40;
pub const MAX_DOCUMENT_BYTES: usize = 1024 * 1024;
pub const MAX_BATCH_BYTES: usize = 4 * 1024 * 1024;

#[derive(Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct EmailRequest {
    pub email: String,
}

#[derive(Serialize, Deserialize)]
pub struct EmailChallenge {
    pub id: Id,
    pub resend_after: u32,
}

#[derive(Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct EmailVerification {
    pub id: Id,
    pub code: String,
}

#[derive(Clone, Copy, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Provider {
    Google,
    Github,
}

impl Provider {
    pub fn name(self) -> &'static str {
        match self {
            Self::Google => "google",
            Self::Github => "github",
        }
    }
}

#[derive(Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct BrowserRequest {
    pub provider: Provider,
    pub port: u16,
}

#[derive(Serialize, Deserialize)]
pub struct Methods {
    pub email: bool,
    pub google: bool,
    pub github: bool,
}

#[derive(Serialize, Deserialize)]
pub struct Session {
    pub account: Id,
    pub username: String,
    pub token: String,
    pub expires_at: Timestamp,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Mutation {
    pub base: Option<Id>,
    pub document: Document,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Exchange {
    pub device: Id,
    pub cursor: i64,
    pub include_originals: bool,
    pub changes: Vec<Mutation>,
}
impl Exchange {
    pub fn validate(&self) -> Result<(), RuleError> {
        if self.device.is_nil() || self.cursor < 0 || self.changes.len() > PAGE_SIZE {
            return Err(RuleError::Invalid("exchange parameters"));
        }
        let mut ids = std::collections::HashSet::new();
        for change in &self.changes {
            change.document.validate()?;
            if !ids.insert(change.document.id)
                || change.base == Some(change.document.version)
                || (!self.include_originals
                    && matches!(&change.document.fact, crate::record::Fact::Original(_)))
                || serde_json::to_vec(&change.document)
                    .map_err(|_| RuleError::Invalid("document"))?
                    .len()
                    > MAX_DOCUMENT_BYTES
            {
                return Err(RuleError::Invalid("sync mutation"));
            }
        }
        Ok(())
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Acknowledgment {
    pub id: Id,
    pub version: Id,
}
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Delta {
    pub cursor: i64,
    pub more: bool,
    pub accepted: Vec<Acknowledgment>,
    pub conflicts: Vec<Document>,
    pub changes: Vec<Document>,
    pub devices: u32,
    pub pending_devices: u32,
}

/// Only the daemon receives the one-time redemption proof. The browser
/// receives the provider URL without an account or a bearer session.
#[derive(Serialize, Deserialize)]
pub struct BrowserSignIn {
    pub id: Id,
    pub url: String,
    pub proof: String,
}

#[derive(Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Redemption {
    pub id: Id,
    pub receipt: Option<String>,
    pub proof: String,
}
