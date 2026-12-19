//! Device-local permissions are never granted by a remote mutation.
use clumsies_memory::{Id, RuleError, Timestamp, recall::Budget};
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default, deny_unknown_fields)]
pub struct Preferences {
    pub budget_ms: Budget,
    pub observe: bool,
    pub recall: bool,
    pub keep_originals: bool,
    pub quote_originals: bool,
    pub sync: bool,
    pub sync_originals: bool,
    pub external_analysis: bool,
    pub local_models: bool,
    pub auto_release: bool,
    pub hosts: Vec<String>,
}
impl Default for Preferences {
    fn default() -> Self {
        Self {
            budget_ms: Budget::default(),
            observe: true,
            recall: true,
            keep_originals: true,
            quote_originals: false,
            sync: true,
            sync_originals: false,
            external_analysis: false,
            local_models: false,
            auto_release: false,
            hosts: Vec::new(),
        }
    }
}
impl Preferences {
    pub fn validate(&self) -> Result<(), RuleError> {
        if (self.sync_originals && !self.sync)
            || self.hosts.len() > 128
            || self.hosts.iter().any(|s| {
                s.is_empty()
                    || s.len() > 96
                    || !s
                        .chars()
                        .all(|c| c.is_ascii_alphanumeric() || matches!(c, '-' | '_' | '.'))
            })
        {
            return Err(RuleError::Invalid("permissions"));
        }
        Ok(())
    }
    pub fn allows(&self, host: &str) -> bool {
        self.hosts.iter().any(|s| s == host)
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Settings {
    pub version: Id,
    pub values: Preferences,
    /// Only a verified, device-local connection can issue a grant. Configure
    /// ignores this field, including when an older client omits it.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub extraction: Option<ExtractionGrant>,
}
impl Default for Settings {
    fn default() -> Self {
        Self {
            version: Id::new_v4(),
            values: Preferences::default(),
            extraction: None,
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub struct ExtractionGrant {
    pub scope: Id,
    /// None refers to the daemon environment. Vault items never follow a
    /// change of account, library directory or endpoint.
    pub credential: Option<Id>,
    pub enabled: bool,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ModelStatus {
    pub origin: String,
    pub model: String,
    pub environment: bool,
    pub connected: bool,
    pub pending: i64,
    pub failed: i64,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ModelCheck {
    pub ticket: Id,
    pub origin: String,
    pub model: String,
    pub conversations: usize,
    pub messages: usize,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct HistoryPreview {
    pub snapshot: Id,
    pub conversations: usize,
    pub messages: usize,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct SyncStatus {
    pub last_success: Option<Timestamp>,
    pub last_error: Option<String>,
    pub pending: i64,
    pub deletions: i64,
    pub devices: u32,
    pub pending_devices: u32,
    pub in_progress: bool,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct IndexStatus {
    pub pending: i64,
    pub ready: bool,
    pub models_ready: bool,
    pub last_error: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Account {
    pub id: Id,
    pub library: Id,
    pub device: Id,
    pub username: String,
    pub server: String,
    pub expires_at: Timestamp,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct LibraryStatus {
    pub account: Account,
    pub settings: Settings,
    #[serde(default)]
    pub installed_hosts: Vec<String>,
    pub generation: i64,
    pub memories: i64,
    pub experiences: i64,
    pub sync: SyncStatus,
    pub index: IndexStatus,
}
#[derive(Clone, Copy, Debug, Default, Deserialize, Serialize, PartialEq, Eq)]
#[serde(rename_all = "snake_case")]
pub enum SystemOneMode {
    #[default]
    Inline,
    Background,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Status {
    pub version: String,
    /// Preview builds can share a version while supporting different commands.
    #[serde(default)]
    pub memory_space: bool,
    pub server: String,
    pub system_one: Option<String>,
    #[serde(default)]
    pub system_one_mode: Option<SystemOneMode>,
    pub extractor: Option<String>,
    #[serde(default)]
    pub model: Option<ModelStatus>,
    pub library: Option<LibraryStatus>,
}

/// Older graph previews did not report installed hooks or the model command.
/// Preserve the missing capability on the wire. Only allow a deferred restart
/// for the compatible revision with no shared extraction endpoint.
pub fn owner_status(mut status: Value, version: &str) -> Value {
    if status.get("model").is_none()
        && status["server"].is_string()
        && (status["version"] == version || status["version"] == "0.21.2")
        && status["memory_space"] == true
        && status.get("extractor") == Some(&Value::Null)
        && let Ok(library) = serde_json::from_value::<LibraryStatus>(status["library"].clone())
        && library.settings.extraction.is_none()
    {
        status["library"]["installed_hosts"] = json!(crate::hosts::installed(
            library.account.library,
            library.settings.values.hosts,
        ));
        status["model_restart_required"] = Value::Bool(true);
    }
    status
}
