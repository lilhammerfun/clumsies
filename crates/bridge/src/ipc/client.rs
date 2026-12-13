//! Start the sibling daemon only when the first connection is unavailable.
//! Never retry an operation after any request bytes have been written.
use super::{
    Command, Duration, Envelope, PathBuf, Problem, Reply, env, home, io, platform, read, timeout,
    write,
};
use std::process::Stdio;

#[derive(Clone)]
pub struct Client {
    root: PathBuf,
    autostart: bool,
}

impl Client {
    pub fn local() -> Result<Self, Problem> {
        let path = home().map_err(|_| Problem::new("home", "请检查个人数据目录的路径和权限。"))?;
        Ok(Self {
            root: path,
            autostart: env::var_os("CLUMSIES_NO_AUTOSTART").is_none(),
        })
    }

    pub fn new(root: PathBuf) -> Self {
        Self {
            root,
            autostart: false,
        }
    }
    pub fn root(&self) -> &std::path::Path {
        &self.root
    }

    pub async fn call(&self, input: Envelope) -> Reply {
        match timeout(Duration::from_secs(75), self.request(input)).await {
            Ok(Ok(answer)) => answer,
            Ok(Err(e)) => {
                tracing::debug!(kind=?e.kind(),"local request did not finish");
                Err(Problem::new(
                    "daemon",
                    "与本机记忆服务的连接中断。请重新打开 Clumsies，确认上次操作的结果。",
                ))
            }
            Err(_) => Err(Problem::new(
                "timeout",
                "本机记忆服务响应超时。请先确认操作是否完成，再决定是否重试。",
            )),
        }
    }

    async fn request(&self, input: Envelope) -> io::Result<Reply> {
        let mut stream = match platform::connect(&self.root).await {
            Ok(stream) => stream,
            Err(e)
                if self.autostart
                    && !matches!(input.command, Command::Shutdown)
                    && matches!(
                        e.kind(),
                        io::ErrorKind::NotFound | io::ErrorKind::ConnectionRefused
                    ) =>
            {
                start()?;
                let deadline = tokio::time::Instant::now() + Duration::from_secs(8);
                loop {
                    tokio::time::sleep(Duration::from_millis(45)).await;
                    match platform::connect(&self.root).await {
                        Ok(stream) => break stream,
                        Err(err) if tokio::time::Instant::now() >= deadline => return Err(err),
                        Err(_) => continue,
                    }
                }
            }
            Err(e) => return Err(e),
        };
        write(&mut stream, &serde_json::to_vec(&input)?).await?;
        let response = read(&mut stream).await?;
        Ok(serde_json::from_slice(&response)?)
    }
}

fn start() -> io::Result<()> {
    let daemon =
        env::current_exe()?.with_file_name(format!("clumsiesd{}", env::consts::EXE_SUFFIX));
    let mut process = tokio::process::Command::new(daemon);
    #[cfg(unix)]
    process.process_group(0);
    #[cfg(windows)]
    process.creation_flags(0x08000000);
    // It owns its process lifetime and instance lock, independent of the GUI
    // or the short-lived host hook that first connected.
    let _child = process
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .kill_on_drop(false)
        .spawn()?;
    Ok(())
}
