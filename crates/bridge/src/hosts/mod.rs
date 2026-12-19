//! Explicit owner action to connect an installed host. Never called on
//! startup, account restore, background sync or an incoming host request.
mod config;
pub mod events;
pub(crate) mod project;
pub mod prompt;

use crate::{
    api::{Command, Envelope, Problem},
    ipc::Client,
    settings::Settings,
};
use clumsies_memory::Id;
use serde::{Deserialize, Serialize};
use std::{
    env,
    path::{Path, PathBuf},
};

#[derive(Clone, Copy, Debug, Deserialize, Serialize, PartialEq, Eq)]
#[serde(rename_all = "snake_case")]
pub enum Host {
    Codex,
    Claude,
}

impl Host {
    pub fn name(self) -> &'static str {
        match self {
            Self::Codex => "codex",
            Self::Claude => "claude",
        }
    }
    fn file(self) -> Result<PathBuf, Problem> {
        let (variable, folder, file) = match self {
            Self::Codex => ("CODEX_HOME", ".codex", "hooks.json"),
            Self::Claude => ("CLAUDE_CONFIG_DIR", ".claude", "settings.json"),
        };
        let home = env::var_os(variable)
            .map(PathBuf::from)
            .or_else(|| dirs::home_dir().map(|v| v.join(folder)))
            .filter(|v| v.is_absolute())
            .ok_or_else(config::unavailable)?;
        Ok(home.join(file))
    }
}

#[derive(Serialize)]
pub struct Connection {
    pub settings: Settings,
    pub file: PathBuf,
    pub connected: bool,
}

/// A host grant may survive removal of the hook file, a moved installation
/// or another account taking ownership. Reading status never repairs files.
pub fn installed(library: Id, authorized: Vec<String>) -> Vec<String> {
    let Ok(path) = env::current_exe() else {
        return Vec::new();
    };
    let executable = path.with_file_name(format!("clumsies{}", env::consts::EXE_SUFFIX));
    authorized
        .into_iter()
        .filter(|name| {
            let host = match name.as_str() {
                "codex" => Host::Codex,
                "claude" => Host::Claude,
                _ => return true,
            };
            host.file()
                .and_then(|file| config::installed(&file, &executable, host, library))
                .unwrap_or(false)
        })
        .collect()
}

/// Only the resident daemon owns the settings CAS. A stale request restores
/// the original file if nobody else edited it in the meantime.
pub async fn connect(
    client: &Client,
    library: Id,
    mut settings: Settings,
    host: Host,
    enabled: bool,
) -> Result<Connection, Problem> {
    let path = host.file()?;
    let executable = env::current_exe()
        .map_err(|_| config::unavailable())?
        .with_file_name(format!("clumsies{}", env::consts::EXE_SUFFIX));
    if enabled && !executable.is_file() {
        return Err(Problem::new(
            "cli",
            "找不到 clumsies 命令行程序。请重新安装完整的 Clumsies 应用。",
        ));
    }
    let edit = tokio::task::spawn_blocking(move || {
        config::apply(&path, &executable, host, library, enabled)
    })
    .await
    .map_err(|_| config::unavailable())??;
    settings.values.hosts.retain(|v| v != host.name());
    if enabled {
        settings.values.hosts.push(host.name().to_owned());
    }
    let response = client
        .call(Envelope {
            library: Some(library),
            command: Command::Configure(settings),
        })
        .await;
    match response {
        Ok(value) => {
            let settings = serde_json::from_value(value).map_err(|_| config::unavailable())?;
            Ok(Connection {
                settings,
                file: edit.path,
                connected: enabled,
            })
        }
        Err(error) => {
            tokio::task::spawn_blocking(move || edit.undo())
                .await
                .map_err(|_| config::unavailable())??;
            Err(error)
        }
    }
}

fn program(path: &Path) -> Result<String, Problem> {
    let path = path
        .to_str()
        .filter(|s| !s.chars().any(char::is_control))
        .ok_or_else(config::unavailable)?;
    #[cfg(unix)]
    return Ok(format!("'{}'", path.replace('\'', r"'\''")));
    #[cfg(windows)]
    {
        // Windows shell expansions inside quoted command strings are unsafe.
        let path = path.strip_prefix(r"\\?\").unwrap_or(path);
        if path.contains(['"', '%', '!', '$', '\u{60}']) {
            return Err(config::unavailable());
        }
        Ok(format!("\"{path}\""))
    }
}
