//! The daemon serializes account transitions. An active request borrows
//! exactly one personal profile through completion, including late callbacks.
mod account;
mod commands;
mod context;
mod model;
mod workers;

use super::{Error, Result, analysis::Services, cloud::Service, index::Index, now, store::Store};
use crate::credentials::{self, CredentialStore, ServerCredentials};
use clumsies_bridge::{
    api::{Command, Envelope, Problem},
    ipc,
    settings::{Account, Status},
};
use clumsies_memory::{Id, sync::Redemption};
use serde::Serialize;
use serde_json::Value;
use std::{
    path::PathBuf,
    sync::{
        Arc,
        atomic::{AtomicBool, Ordering},
    },
};
use tokio::{
    sync::{Mutex, Notify, RwLock},
    task::JoinSet,
};

pub struct Daemon {
    root: PathBuf,
    server: String,
    credentials: Arc<dyn CredentialStore>,
    services: Services,
    login: Mutex<Option<Pending>>,
    active: RwLock<Option<Active>>,
}

struct Pending {
    service: Service,
    redemption: Redemption,
    receipts: tokio::sync::mpsc::Receiver<String>,
    // Dropping the pending login closes its loopback listener.
    _listener: JoinSet<()>,
}

struct Active {
    profile: Arc<Profile>,
    workers: JoinSet<()>,
    services: Services,
    extraction: JoinSet<()>,
    verified: Arc<Mutex<model::Verification>>,
}

struct Profile {
    account: Account,
    token: String,
    service: Service,
    db: Store,
    index: Index,
    synchronize: Mutex<()>,
    hook_context: Mutex<context::HookContext>,
    invalid: AtomicBool,
    changed: Notify,
    index_pending: Notify,
    analysis_pending: Notify,
}

impl Profile {
    fn expired(&self) -> bool {
        self.invalid.load(Ordering::Acquire) || self.account.expires_at <= now()
    }

    fn wake(&self) {
        self.changed.notify_one();
        self.index_pending.notify_one();
        self.analysis_pending.notify_one();
    }
}

fn json(value: impl Serialize) -> Result<Value> {
    Ok(serde_json::to_value(value)?)
}

impl Daemon {
    pub async fn open(root: PathBuf) -> std::result::Result<Self, Problem> {
        Self::initialize(root).await.map_err(|e| e.problem())
    }

    async fn initialize(root: PathBuf) -> Result<Self> {
        let credentials = credentials::for_root(&root);
        let default = if cfg!(debug_assertions) {
            "http://127.0.0.1:8080"
        } else {
            "https://app.clumsies.ai"
        };
        let server = std::env::var("CLUMSIES_SERVER_URL").unwrap_or_else(|_| default.into());
        let url = super::http::endpoint(&server)?;
        if url.as_str() != "https://app.clumsies.ai/"
            && !(url.host_str() == Some("127.0.0.1") && url.path() == "/")
        {
            return Err(Error::Denied);
        }
        let app = Self {
            root,
            credentials,
            server: Service::new(&server)?.address().to_owned(),
            services: Services::configured(),
            login: Mutex::new(None),
            active: RwLock::new(None),
        };
        if let Some(stored) = app.vault(|v| v.load()).await? {
            if stored.expires_at <= now() {
                app.vault(|v| v.clear()).await?;
            } else if stored.server_url == app.server {
                app.activate(stored, false).await?;
            }
        }
        Ok(app)
    }

    async fn expire_if_needed(&self) -> Result<()> {
        if !self
            .active
            .read()
            .await
            .as_ref()
            .is_some_and(|v| v.profile.expired())
        {
            return Ok(());
        }
        let _login = self.login.lock().await;
        let mut active = self.active.write().await;
        if active.as_ref().is_some_and(|v| v.profile.expired())
            && let Some(old) = active.take()
        {
            old.close().await;
            self.vault(|v| v.clear()).await?;
        }
        Ok(())
    }

    async fn dispatch(&self, input: Envelope) -> Result<Value> {
        self.expire_if_needed().await?;
        let library = input.library;
        match input.command {
            Command::Status => {
                let active = self.active.read().await;
                let library = match active.as_ref() {
                    Some(open) => Some(open.profile.status().await?),
                    None => None,
                };
                let model = match (active.as_ref(), library.as_ref()) {
                    (Some(open), Some(library)) => open.model_status(&library.settings).await?,
                    _ => None,
                };
                json(Status {
                    version: env!("CARGO_PKG_VERSION").into(),
                    memory_space: true,
                    server: self.server.clone(),
                    system_one: self.services.judge.as_ref().map(|service| service.origin()),
                    system_one_mode: self.services.judge_mode(),
                    extractor: model
                        .as_ref()
                        .filter(|m| m.connected)
                        .map(|m| m.origin.clone()),
                    model,
                    library,
                })
            }
            Command::LoginMethods => json(Service::new(&self.server)?.methods().await?),
            Command::SendEmail(input) => {
                self.require_signed_out().await?;
                json(Service::new(&self.server)?.send(input).await?)
            }
            Command::VerifyEmail(input) => json(self.verify(input).await?),
            Command::BrowserLogin { provider } => json(self.browser(provider).await?),
            Command::CancelLogin { id } => {
                let mut login = self.login.lock().await;
                if login.as_ref().is_some_and(|v| v.redemption.id == id) {
                    *login = None;
                }
                json(())
            }
            Command::CompleteLogin { id } => json(self.complete(id).await?),
            Command::Logout => json(self.logout(library).await?),
            Command::CheckModel(source) => self.check_model(library, source).await,
            Command::ConnectModel {
                ticket,
                include_history,
            } => self.connect_model(library, ticket, include_history).await,
            Command::DisconnectModel { version } => self.disconnect_model(library, version).await,
            command => {
                let active = self.active.read().await;
                let open = model::owner(active.as_ref(), library)?;
                open.profile.execute(&open.services, command).await
            }
        }
    }
}

impl ipc::Service for Daemon {
    async fn close(&self) {
        if let Some(active) = self.active.write().await.take() {
            active.close().await;
        }
    }

    async fn handle(&self, input: Envelope) -> ipc::Reply {
        self.dispatch(input).await.map_err(|error| {
            let problem = error.problem();
            tracing::debug!(code=%problem.code,"local command declined");
            problem
        })
    }
}
