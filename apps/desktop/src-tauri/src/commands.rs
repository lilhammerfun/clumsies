//! Desktop access is restricted to owner operations. Files are selected in
//! a native dialog and tokens never enter the webview.
use clumsies_bridge::{
    api::{BrowserChallenge, Command, Envelope, Problem},
    hosts::{self, Connection, Host},
    ipc::{Client, Reply},
    session::{self, ImportReport},
    settings::Settings,
};
use clumsies_memory::Id;
use std::sync::{
    Arc, Mutex, Weak,
    atomic::{AtomicBool, Ordering},
};
use tauri::{AppHandle, State, ipc::Channel};
use tauri_plugin_dialog::DialogExt;
use tauri_plugin_opener::OpenerExt;

#[tauri::command]
pub async fn memory(request: Envelope) -> Reply {
    match request.command {
        Command::Status => Client::local()?
            .call(request)
            .await
            .map(crate::upgrade::desktop_status),
        Command::LoginMethods
        | Command::SendEmail(_)
        | Command::VerifyEmail(_)
        | Command::CancelLogin { .. }
        | Command::CompleteLogin { .. }
        | Command::Logout
        | Command::Configure(_)
        | Command::CheckModel(_)
        | Command::ConnectModel { .. }
        | Command::DisconnectModel { .. }
        | Command::RetryExtraction { .. }
        | Command::PreviewHistory
        | Command::ProcessHistory { .. }
        | Command::Sync
        | Command::Rebuild
        | Command::GraphOverview
        | Command::GraphSearch(_)
        | Command::GraphNeighbors { .. }
        | Command::Query(_)
        | Command::Entities { .. }
        | Command::EntityMemories { .. }
        | Command::ResolveIdentity(_)
        | Command::Detail { .. }
        | Command::Source(_)
        | Command::Provided { .. }
        | Command::Change { .. }
        | Command::Protect { .. }
        | Command::Delete { .. }
        | Command::ReleaseOriginals { .. }
        | Command::Capacity { .. } => Client::local()?.call(request).await,
        Command::Host(_)
        | Command::Import(_)
        | Command::Shutdown
        | Command::BrowserLogin { .. } => Err(Problem::new("denied", "无法从窗口执行该操作。")),
    }
}

#[tauri::command]
pub async fn connect_host(
    library: Id,
    settings: Settings,
    host: Host,
    enabled: bool,
) -> Result<Connection, Problem> {
    hosts::connect(&Client::local()?, library, settings, host, enabled).await
}

// A weak reference expires on every exit path, including picker cancellation.
#[derive(Default)]
pub struct Imports(Mutex<Option<(Id, Weak<AtomicBool>)>>);

impl Imports {
    fn start(&self, library: Id) -> Result<Arc<AtomicBool>, Problem> {
        let mut active = self.0.lock().unwrap_or_else(|error| error.into_inner());
        if active
            .as_ref()
            .is_some_and(|(_, job)| job.strong_count() > 0)
        {
            return Err(Problem::new(
                "busy",
                "正在导入另一段对话。请等它完成后再选择文件。",
            ));
        }
        let cancel = Arc::new(AtomicBool::new(false));
        *active = Some((library, Arc::downgrade(&cancel)));
        Ok(cancel)
    }

    fn cancel(&self, library: Id) {
        let active = self.0.lock().unwrap_or_else(|error| error.into_inner());
        if let Some((owner, job)) = active.as_ref()
            && *owner == library
            && let Some(cancel) = job.upgrade()
        {
            cancel.store(true, Ordering::Release);
        }
    }
}

#[tauri::command]
pub fn cancel_import(imports: State<'_, Imports>, library: Id) {
    imports.cancel(library)
}

#[tauri::command]
pub async fn import_session(
    app: AppHandle,
    imports: State<'_, Imports>,
    library: Id,
    progress: Channel<ImportReport>,
) -> Result<Option<ImportReport>, Problem> {
    let cancel = imports.start(library)?;
    let selected = tokio::task::spawn_blocking(move || {
        app.dialog()
            .file()
            .add_filter("Agent Session", &["jsonl"])
            .blocking_pick_file()
    })
    .await
    .map_err(|_| Problem::new("picker", "无法打开文件选择器。"))?;
    let Some(file) = selected else {
        return Ok(None);
    };
    let path = file
        .into_path()
        .map_err(|_| Problem::new("path", "请选择本地会话文件。"))?;
    session::import_with_progress(&Client::local()?, library, &path, |report| {
        !cancel.load(Ordering::Acquire) && progress.send(report.clone()).is_ok()
    })
    .await
    .map(Some)
}

#[tauri::command]
pub async fn open_sign_in(
    app: AppHandle,
    provider: clumsies_memory::sync::Provider,
) -> Result<Id, Problem> {
    let client = Client::local()?;
    let reply = client
        .call(Envelope {
            library: None,
            command: Command::BrowserLogin { provider },
        })
        .await?;
    // The daemon checks the provider URL and keeps the single-use proof.
    let challenge: BrowserChallenge = serde_json::from_value(reply)
        .map_err(|_| Problem::new("login", "登录链接无效，请重新登录。"))?;
    if app.opener().open_url(challenge.url, None::<&str>).is_err() {
        let _ = client
            .call(Envelope {
                library: None,
                command: Command::CancelLogin { id: challenge.id },
            })
            .await;
        return Err(Problem::new("browser", "无法打开系统浏览器。"));
    }
    Ok(challenge.id)
}
