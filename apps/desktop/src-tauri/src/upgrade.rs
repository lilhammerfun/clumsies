//! The owner can switch from the running legacy service to the one in this
//! bundle. The webview never gets a general-purpose shutdown operation.
use clumsies_bridge::{
    api::{Command, Envelope, Problem},
    ipc::Client,
    settings::owner_status,
};
use serde_json::Value;
use tokio::sync::Mutex;

static SWITCH: Mutex<()> = Mutex::const_new(());

pub(super) fn desktop_status(status: Value) -> Value {
    owner_status(status, env!("CARGO_PKG_VERSION"))
}

#[tauri::command]
pub async fn start_memory_space() -> Result<(), Problem> {
    let _guard = SWITCH.lock().await;
    let client = Client::local()?;
    let status = || {
        client.call(Envelope {
            library: None,
            command: Command::Status,
        })
    };
    // Another window may already have performed the switch since the prompt.
    let current = status().await?;
    if ready(&current) {
        return Ok(());
    }
    if !legacy(&current) || std::env::var_os("CLUMSIES_NO_AUTOSTART").is_some() {
        return Err(unavailable());
    }

    // The server drains pending requests and releases the writer lock before
    // acknowledging shutdown. A fresh status request starts the sibling binary.
    client
        .call(Envelope {
            library: None,
            command: Command::Shutdown,
        })
        .await?;
    if !ready(&status().await?) {
        return Err(unavailable());
    }
    Ok(())
}

fn ready(status: &Value) -> bool {
    status["memory_space"] == true && status.get("model").is_some()
}

fn legacy(status: &Value) -> bool {
    (status.get("memory_space").is_none() || status["memory_space"] == true)
        && status.get("model").is_none()
        && status["version"].is_string()
        && status["server"].is_string()
        && status.get("library").is_some()
}

fn unavailable() -> Problem {
    Problem::new("protocol", "请退出旧版 Clumsies，再用新版打开。")
}

#[cfg(test)]
mod tests {
    use super::*;
    use clumsies_bridge::settings::{IndexStatus, Settings, SyncStatus};
    use clumsies_memory::Id;
    use serde_json::json;

    #[test]
    fn only_compatible_graph_sessions_can_defer_restart_until_model_setup() {
        let id = Id::new_v4();
        let mut old = json!({
            "version": env!("CARGO_PKG_VERSION"), "server":"http://localhost",
            "memory_space":true, "extractor":null,
            "library":{
                "account":{"id":id, "library":id, "device":id, "username":"demo",
                           "server":"http://localhost","expires_at":9999999999999i64},
                "settings":Settings::default(), "generation":1, "experiences":2, "memories":0,
                "sync":SyncStatus::default(), "index":IndexStatus::default()
            }
        });
        for version in ["0.21.2", env!("CARGO_PKG_VERSION")] {
            old["version"] = json!(version);
            let compatible = desktop_status(old.clone());
            assert_eq!(compatible["model_restart_required"], true);
            assert_eq!(compatible["library"]["installed_hosts"], json!([]));
            assert!(!ready(&compatible));
            assert!(legacy(&compatible));
        }
        for (field, value) in [
            ("memory_space", json!(false)),
            ("version", json!("0.21.1")),
            ("version", json!("0.22.0")),
            ("extractor", json!("https://example.org")),
            ("library", Value::Null),
            ("model", Value::Null),
        ] {
            let mut other = old.clone();
            other[field] = value;
            assert_eq!(desktop_status(other.clone()), other);
        }
        old.as_object_mut().unwrap().remove("extractor");
        assert_eq!(desktop_status(old.clone()), old);
    }

    #[test]
    fn only_a_recognized_legacy_service_can_be_restarted() {
        let mut old = json!({"version":"0.21.1","server":"http://localhost","library":null});
        assert!(legacy(&old));
        old["memory_space"] = json!(true);
        assert!(legacy(&old));
        old["model"] = Value::Null;
        assert!(ready(&old));
        assert!(!legacy(&old));
        old.as_object_mut().unwrap().remove("model");
        old["memory_space"] = json!(false);
        assert!(!legacy(&old));
        assert!(!legacy(&json!({"version":"0.21.1"})));
        assert!(!legacy(&Value::Null));
    }
}
