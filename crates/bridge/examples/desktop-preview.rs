//! Development only. Forward a single browser request to an already-running sample device.
use clumsies_bridge::{
    api::{Command, Envelope, Problem},
    ipc::{Client, Reply},
};
use std::{env, io, path::PathBuf};

#[tokio::main(flavor = "current_thread")]
async fn main() -> Result<(), Box<dyn std::error::Error>> {
    let home = PathBuf::from(env::var("CLUMSIES_PREVIEW_HOME")?).canonicalize()?;
    let request = serde_json::from_reader(io::stdin().lock())?;
    let response = dispatch(Client::new(home), request).await;
    serde_json::to_writer(io::stdout().lock(), &response)?;
    Ok(())
}

async fn dispatch(client: Client, request: Envelope) -> Reply {
    match request.command {
        Command::Status
        | Command::GraphOverview
        | Command::GraphSearch(_)
        | Command::GraphNeighbors { .. }
        | Command::Detail { .. }
        | Command::Source(_)
        | Command::Provided { .. }
        | Command::Change { .. }
        | Command::Protect { .. }
        | Command::Delete { .. }
        | Command::ReleaseOriginals { .. }
        | Command::Capacity { .. } => client.call(request).await,
        _ => Err(Problem::new("preview", "请在桌面客户端中使用此功能。")),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[tokio::test]
    async fn preview_rejects_device_and_account_commands_before_connecting() {
        let device = tempfile::tempdir().unwrap();
        let client = Client::new(device.path().to_owned());
        for command in [
            Command::LoginMethods,
            Command::Logout,
            Command::Sync,
            Command::Rebuild,
            Command::Shutdown,
            Command::CheckModel(clumsies_bridge::api::ModelSource::Environment),
            Command::PreviewHistory,
        ] {
            let request = Envelope {
                command,
                library: None,
            };
            let problem = dispatch(client.clone(), request).await.unwrap_err();
            assert_eq!(problem.code, "preview");
        }
    }
}
