//! Merge only the generated hook groups. Preserve unrelated handlers,
//! configuration and user edits, including during rollback.
use super::{Host, Id, Path, PathBuf, Problem, program};
use serde_json::{Value, json};
use std::{fs, io::Write};

pub(super) fn unavailable() -> Problem {
    Problem::new(
        "host_config",
        "无法更新应用的接入配置。请检查配置文件的写入权限和 JSON 格式。如果其他程序刚刚修改过文件，请重试。",
    )
}

pub(super) struct Edit {
    pub path: PathBuf,
    previous: Option<Vec<u8>>,
    current: Option<Vec<u8>>,
}
impl Edit {
    fn store(&self, expected: Option<&[u8]>, new: Option<&[u8]>) -> Result<(), Problem> {
        if expected == new {
            return Ok(());
        }
        let folder = self.path.parent().ok_or_else(unavailable)?;
        fs::create_dir_all(folder).map_err(|_| unavailable())?;
        let Some(body) = new else {
            if read(&self.path)?.as_deref() != expected {
                return Err(unavailable());
            }
            return fs::remove_file(&self.path).map_err(|_| unavailable());
        };
        let mut file = tempfile::NamedTempFile::new_in(folder).map_err(|_| unavailable())?;
        file.write_all(body)
            .and_then(|_| file.as_file().sync_all())
            .map_err(|_| unavailable())?;
        if read(&self.path)?.as_deref() != expected {
            return Err(unavailable());
        }
        file.persist(&self.path).map_err(|_| unavailable())?;
        Ok(())
    }
    pub fn undo(self) -> Result<(), Problem> {
        self.store(self.current.as_deref(), self.previous.as_deref())
    }
}

fn read(path: &Path) -> Result<Option<Vec<u8>>, Problem> {
    match fs::symlink_metadata(path) {
        Ok(meta) if meta.is_file() && meta.len() <= 8 * 1024 * 1024 => {
            fs::read(path).map(Some).map_err(|_| unavailable())
        }
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => Ok(None),
        _ => Err(unavailable()),
    }
}

fn events(host: Host) -> &'static [&'static str] {
    match host {
        Host::Codex => &[
            "SessionStart",
            "UserPromptSubmit",
            "PostToolUse",
            "Stop",
            "Interrupt",
        ],
        Host::Claude => &["SessionStart", "UserPromptSubmit", "PostToolUse", "Stop"],
    }
}

pub(super) fn installed(
    path: &Path,
    executable: &Path,
    host: Host,
    library: Id,
) -> Result<bool, Problem> {
    let Some(bytes) = read(path)? else {
        return Ok(false);
    };
    let source: Value = serde_json::from_slice(&bytes).map_err(|_| unavailable())?;
    let expected = format!(
        "{} hook --host {} --managed {library}",
        program(executable)?,
        host.name()
    );
    Ok(executable.is_file()
        && events(host).iter().all(|&event| {
            source["hooks"][event].as_array().is_some_and(|groups| {
                groups.iter().any(|group| {
                    group["hooks"].as_array().is_some_and(|commands| {
                        commands.iter().any(|command| {
                            command["type"] == "command" && command["command"] == expected
                        })
                    })
                })
            })
        }))
}

pub(super) fn apply(
    path: &Path,
    executable: &Path,
    host: Host,
    library: Id,
    enabled: bool,
) -> Result<Edit, Problem> {
    let previous = read(path)?;
    let source: Value =
        serde_json::from_slice(previous.as_deref().unwrap_or(b"{}")).map_err(|_| unavailable())?;
    let mut data = source.clone();
    let root = data.as_object_mut().ok_or_else(unavailable)?;
    let hooks = root
        .entry("hooks")
        .or_insert_with(|| json!({}))
        .as_object_mut()
        .ok_or_else(unavailable)?;
    let signature = format!(" hook --host {} --managed ", host.name());
    let command = format!("{}{}{library}", program(executable)?, signature);
    for &event in events(host) {
        let groups = hooks
            .entry(event)
            .or_insert_with(|| json!([]))
            .as_array_mut()
            .ok_or_else(unavailable)?;
        groups.retain(|group| {
            let Some(list) = group.get("hooks").and_then(Value::as_array) else {
                return true;
            };
            if list.len() != 1 || list[0]["type"] != "command" {
                return true;
            }
            let old = list[0]["command"]
                .as_str()
                .and_then(|s| s.rsplit_once(&signature))
                .and_then(|(_, value)| value.parse::<Id>().ok());
            !old.is_some_and(|owner| enabled || library == owner)
        });
        if enabled {
            groups.push(json!({"hooks":[{"type":"command","command":command,"timeout":(if event=="Interrupt"{2}else{5})}]}));
        }
        if groups.is_empty() {
            hooks.remove(event);
        }
    }
    if hooks.is_empty() {
        root.remove("hooks");
    }
    let current = if data == source {
        previous.clone()
    } else {
        let mut bytes = serde_json::to_vec_pretty(&data).map_err(|_| unavailable())?;
        bytes.push(b'\n');
        Some(bytes)
    };
    let edit = Edit {
        path: path.to_owned(),
        previous,
        current,
    };
    edit.store(edit.previous.as_deref(), edit.current.as_deref())?;
    Ok(edit)
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn status_verifies_every_event_and_the_current_account_without_editing_files() {
        let folder = tempfile::tempdir().unwrap();
        let path = folder.path().join("hooks.json");
        let exe = folder.path().join("My App");
        let id = Id::new_v4();
        for host in [Host::Codex, Host::Claude] {
            apply(&path, &exe, host, id, true).unwrap();
            assert!(!installed(&path, &exe, host, id).unwrap());
            fs::write(&exe, b"test").unwrap();
            assert!(installed(&path, &exe, host, id).unwrap());
            assert!(!installed(&path, &exe, host, Id::new_v4()).unwrap());
            let mut config: Value = serde_json::from_slice(&fs::read(&path).unwrap()).unwrap();
            config["hooks"]["Stop"] = json!([]);
            let changed = config.to_string();
            fs::write(&path, &changed).unwrap();
            assert!(!installed(&path, &exe, host, id).unwrap());
            assert_eq!(fs::read_to_string(&path).unwrap(), changed);
            fs::remove_file(&exe).unwrap();
        }
    }
    #[test]
    fn preserve_other_hooks_detect_concurrent_changes_and_only_remove_our_binding() {
        let folder = tempfile::tempdir().unwrap();
        let path = folder.path().join("hooks.json");
        let other = json!({"hooks":{"Stop":[{"hooks":[{"type":"command","command":"mine"}]}]},"existed":42});
        fs::write(&path, other.to_string()).unwrap();
        let binary = folder.path().join("My App").join("clumsies");
        let id = Id::new_v4();
        let edit = |id, enabled| apply(&path, &binary, Host::Codex, id, enabled).unwrap();
        edit(id, true);
        let first = fs::read(&path).unwrap();
        edit(id, true);
        edit(Id::new_v4(), false);
        assert_eq!(fs::read(&path).unwrap(), first);
        let removed = edit(id, false);
        let after: Value = serde_json::from_slice(&fs::read(&path).unwrap()).unwrap();
        assert_eq!(after, other);
        fs::write(&path, b"broken json").unwrap();
        assert!(removed.undo().is_err());
        assert!(apply(&path, &binary, Host::Claude, id, true).is_err());
        assert_eq!(fs::read(&path).unwrap(), b"broken json");
    }
}
