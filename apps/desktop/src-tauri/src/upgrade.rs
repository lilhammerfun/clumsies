//! The owner can switch from the running legacy service to the one in this
//! bundle. The webview never gets a general-purpose shutdown operation.
use clumsies_bridge::{
    api::{Command, Envelope, Problem},
    ipc::Client,
};
use serde_json::Value;
use tokio::sync::Mutex;

static SWITCH: Mutex<()> = Mutex::const_new(());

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
    if current["memory_space"] == true {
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
    if status().await?["memory_space"] != true {
        return Err(unavailable());
    }
    Ok(())
}

fn legacy(status: &Value) -> bool {
    status.get("memory_space").is_none()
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
    use serde_json::json;

    #[test]
    fn only_a_recognized_legacy_service_can_be_restarted() {
        let mut old = json!({"version":"0.21.1","server":"http://localhost","library":null});
        assert!(legacy(&old));
        old["memory_space"] = json!(true);
        assert!(!legacy(&old));
        old["memory_space"] = json!(false);
        assert!(!legacy(&old));
        assert!(!legacy(&json!({"version":"0.21.1"})));
        assert!(!legacy(&Value::Null));
    }
}
