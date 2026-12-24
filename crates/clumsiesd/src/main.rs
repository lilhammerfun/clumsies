//! The single personal writer is independent of the desktop window.

use clumsies_bridge::ipc;
use clumsiesd::personal::Daemon;
use std::{
    fs, io,
    sync::{Arc, Mutex},
};
use tokio::signal;
use tracing_subscriber::EnvFilter;

#[tokio::main]
async fn main() -> Result<(), Box<dyn std::error::Error>> {
    let root = ipc::home()?;
    let server = match ipc::Server::bind(&root) {
        Ok(server) => server,
        Err(error) if error.kind() == io::ErrorKind::AddrInUse => return Ok(()),
        Err(error) => return Err(error.into()),
    };
    let log = root.join("clumsiesd.log");
    if log.metadata().is_ok_and(|m| m.len() > 4 * 1024 * 1024) {
        fs::rename(&log, root.join("clumsiesd.previous.log"))?;
    }
    let file = fs::OpenOptions::new().create(true).append(true).open(log)?;
    tracing_subscriber::fmt()
        .with_ansi(false)
        .with_env_filter(
            EnvFilter::try_from_env("CLUMSIES_LOG")
                .unwrap_or_else(|_| "warn,clumsiesd=info".into()),
        )
        .with_writer(Mutex::new(file))
        .init();
    let app = Arc::new(Daemon::open(root).await.inspect_err(|problem| {
        tracing::error!(code=%problem.code,"failed to open personal memory service");
    })?);
    tracing::info!(version = env!("CARGO_PKG_VERSION"), "personal memory ready");
    let result = server.run(app, signal_received()).await;
    tracing::info!("personal memory stopped");
    Ok(result?)
}

async fn signal_received() {
    #[cfg(unix)]
    if let Ok(mut terminate) = signal::unix::signal(signal::unix::SignalKind::terminate()) {
        tokio::select! {_=signal::ctrl_c()=>(),_=terminate.recv()=>()}
        return;
    }
    let _ = signal::ctrl_c().await;
}
