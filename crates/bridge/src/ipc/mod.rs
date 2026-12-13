//! One owner, one writer, one framed request per local connection.
mod client;
#[cfg(unix)]
#[path = "unix.rs"]
mod platform;
#[cfg(windows)]
#[path = "windows.rs"]
mod platform;

use crate::api::{Command, Envelope, Problem};
pub use client::Client;
use std::{
    env,
    fs::{self, File},
    io,
    path::{Path, PathBuf},
    sync::Arc,
    time::Duration,
};
use tokio::{
    io::{AsyncRead, AsyncReadExt, AsyncWrite, AsyncWriteExt},
    task::JoinSet,
    time::timeout,
};

const MAX_FRAME: usize = 8 * 1024 * 1024;
const MAX_IN_FLIGHT: usize = 16;
pub type Reply = Result<serde_json::Value, Problem>;

pub trait Service: Send + Sync + 'static {
    fn handle(&self, envelope: Envelope) -> impl Future<Output = Reply> + Send;
    fn close(&self) -> impl Future<Output = ()> + Send;
}

pub fn home() -> io::Result<PathBuf> {
    let path = match env::var_os("CLUMSIES_HOME") {
        Some(custom) => PathBuf::from(custom),
        None => dirs::data_local_dir()
            .ok_or_else(|| io::Error::other("missing local data directory"))?
            .join("Clumsies")
            // Keep local testing separate from the installed app's daemon and keychain item.
            .join(if cfg!(debug_assertions) {
                "Personal Dev"
            } else {
                "Personal"
            }),
    };
    if !path.is_absolute() {
        return Err(io::Error::other("CLUMSIES_HOME must be absolute"));
    }
    platform::private_directory(&path)?;
    path.canonicalize()
}

pub struct Server {
    listener: platform::Listener,
    _instance: File,
}

impl Server {
    /// Acquire the lock before opening HawDB. The OS releases it on process exit.
    pub fn bind(root: &Path) -> io::Result<Self> {
        platform::private_directory(root)?;
        let lock = fs::OpenOptions::new()
            .create(true)
            .truncate(false)
            .read(true)
            .write(true)
            .open(root.join("daemon.lock"))?;
        lock.try_lock().map_err(|_| {
            io::Error::new(
                io::ErrorKind::AddrInUse,
                "another daemon holds this directory",
            )
        })?;
        Ok(Self {
            listener: platform::Listener::bind(root)?,
            _instance: lock,
        })
    }

    /// A successful stop confirms the writer has closed and the next daemon
    /// can acquire its lock. Keep the stop connections open while draining.
    pub async fn run(
        mut self,
        app: Arc<impl Service>,
        stop: impl Future<Output = ()>,
    ) -> io::Result<()> {
        let mut requests = JoinSet::new();
        let mut confirmations = Vec::new();
        tokio::pin!(stop);
        let result = loop {
            tokio::select! {
                _ = &mut stop => break Ok(()),
                done = requests.join_next(), if !requests.is_empty() => {
                    match done {
                        Some(Ok(Some(connection))) => {
                            confirmations.push(connection);
                            break Ok(());
                        }
                        Some(Err(_)) => tracing::warn!("local handler failed"),
                        _ => {}
                    }
                }
                incoming = self.listener.accept(), if requests.len() < MAX_IN_FLIGHT => {
                    let connection = match incoming {
                        Ok(stream) => stream,
                        Err(error) => break Err(error),
                    };
                    let app = app.clone();
                    requests.spawn(async move {
                        match respond(connection, app).await {
                            Ok(deferred) => deferred,
                            Err(error) => {
                                tracing::debug!(kind = ?error.kind(), "closed local request");
                                None
                            }
                        }
                    });
                }
            }
        };
        drop(self.listener);
        while let Some(done) = requests.join_next().await {
            if let Ok(Some(connection)) = done {
                confirmations.push(connection);
            }
        }
        app.close().await;
        drop(self._instance);
        for mut connection in confirmations {
            let _ = send(&mut connection, Ok(serde_json::Value::Null)).await;
        }
        result
    }
}

fn timed_out() -> io::Error {
    io::ErrorKind::TimedOut.into()
}

async fn respond<T: AsyncRead + AsyncWrite + Unpin>(
    mut stream: T,
    app: Arc<impl Service>,
) -> io::Result<Option<T>> {
    let body = timeout(Duration::from_secs(4), read(&mut stream))
        .await
        .map_err(|_| timed_out())??;
    let answer = match serde_json::from_slice::<Envelope>(&body) {
        Ok(Envelope {
            command: Command::Shutdown,
            ..
        }) => return Ok(Some(stream)),
        Ok(input) => app.handle(input).await,
        Err(_) => Err(Problem::new(
            "invalid",
            "本机请求格式错误，请检查客户端版本。",
        )),
    };
    send(&mut stream, answer).await?;
    Ok(None)
}

async fn send(stream: &mut (impl AsyncWrite + Unpin), answer: Reply) -> io::Result<()> {
    let bytes = serde_json::to_vec(&answer)?;
    let bytes = if bytes.len() > MAX_FRAME {
        serde_json::to_vec(&Reply::Err(Problem::new(
            "too_large",
            "结果过大，请缩小查看范围。",
        )))?
    } else {
        bytes
    };
    timeout(Duration::from_secs(4), write(stream, &bytes))
        .await
        .map_err(|_| timed_out())?
}

async fn read(stream: &mut (impl AsyncRead + Unpin)) -> io::Result<Vec<u8>> {
    let length = stream.read_u32().await? as usize;
    if !(1..=MAX_FRAME).contains(&length) {
        return Err(io::ErrorKind::InvalidData.into());
    }
    let mut body = vec![0; length];
    stream.read_exact(&mut body).await?;
    Ok(body)
}
async fn write(stream: &mut (impl AsyncWrite + Unpin), bytes: &[u8]) -> io::Result<()> {
    if bytes.len() > MAX_FRAME {
        return Err(io::ErrorKind::InvalidInput.into());
    }
    stream.write_u32(bytes.len() as u32).await?;
    stream.write_all(bytes).await?;
    stream.flush().await
}

#[cfg(test)]
mod tests {
    use super::*;
    struct Echo;
    impl Service for Echo {
        async fn close(&self) {}
        async fn handle(&self, input: Envelope) -> Reply {
            Ok(serde_json::json!(input.library))
        }
    }
    #[tokio::test]
    async fn stop_is_a_restart_barrier() {
        struct Writer;
        impl Service for Writer {
            async fn handle(&self, _: Envelope) -> Reply {
                panic!("the transport must handle shutdown")
            }
            async fn close(&self) {
                tokio::time::sleep(Duration::from_millis(50)).await;
            }
        }
        let dir = tempfile::tempdir().unwrap();
        let root = dir.path().join("profile");
        let server = Server::bind(&root).unwrap();
        let worker = tokio::spawn(server.run(Arc::new(Writer), std::future::pending()));
        let client = Client::new(root.clone());
        client
            .call(Envelope {
                library: None,
                command: Command::Shutdown,
            })
            .await
            .unwrap();
        let _restarted = Server::bind(&root).unwrap();
        worker.await.unwrap().unwrap();
    }

    #[tokio::test]
    async fn one_instance_and_request_per_connection() {
        let dir = tempfile::tempdir().unwrap();
        let root = dir.path().join("profile");
        let path = root.as_path();
        platform::private_directory(path).unwrap();
        let server = Server::bind(path).unwrap();
        assert!(Server::bind(path).is_err());
        let (finish, stop) = tokio::sync::oneshot::channel();
        let worker = tokio::spawn(async move {
            server
                .run(Arc::new(Echo), async {
                    let _ = stop.await;
                })
                .await
        });
        let id = uuid::Uuid::new_v4();
        let result = Client::new(path.to_owned())
            .call(Envelope {
                library: Some(id),
                command: Command::Status,
            })
            .await
            .unwrap();
        assert_eq!(result, id.to_string());
        finish.send(()).unwrap();
        worker.await.unwrap().unwrap();
        let _restarted = Server::bind(path).unwrap();
    }
}
