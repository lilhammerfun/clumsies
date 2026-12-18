//! Device-local permissions are never granted by a remote mutation.
use clumsies_memory::{Id, RuleError, Timestamp, recall::Budget};
use serde::{Deserialize, Serialize};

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
}
impl Default for Settings {
    fn default() -> Self {
        Self {
            version: Id::new_v4(),
            values: Preferences::default(),
        }
    }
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
    pub library: Option<LibraryStatus>,
}
