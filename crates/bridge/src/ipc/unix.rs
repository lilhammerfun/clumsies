//! Local stream transport shared by macOS and Linux. Peers must have the
//! same effective user. The directory and the socket are owner-only.
use super::{Path, PathBuf, io};
use std::{
    fs,
    os::unix::fs::{DirBuilderExt, FileTypeExt, MetadataExt, PermissionsExt},
};
use tokio::net::{UnixListener, UnixStream};

pub(super) fn spawn_daemon(daemon: &Path) -> io::Result<()> {
    use std::process::Stdio;
    // It owns its process lifetime and instance lock, independent of the GUI
    // or the short-lived host hook that first connected.
    let _child = tokio::process::Command::new(daemon)
        .process_group(0)
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .kill_on_drop(false)
        .spawn()?;
    Ok(())
}

fn user() -> u32 {
    // SAFETY: geteuid takes no arguments, owns no pointers and cannot fail.
    unsafe { libc::geteuid() }
}

pub(super) fn private_directory(path: &Path) -> io::Result<()> {
    fs::DirBuilder::new()
        .recursive(true)
        .mode(0o700)
        .create(path)?;
    let meta = fs::symlink_metadata(path)?;
    if !meta.is_dir() || meta.uid() != user() || meta.mode() & 0o077 != 0 {
        return Err(io::Error::new(
            io::ErrorKind::PermissionDenied,
            "expected a directory restricted to its owner",
        ));
    }
    Ok(())
}

fn endpoint(home: &Path) -> io::Result<PathBuf> {
    use sha2::{Digest, Sha256};
    use std::os::unix::ffi::OsStrExt;
    let hash = format!("{:x}", Sha256::digest(home.as_os_str().as_bytes()));
    let directory = Path::new("/tmp").join(format!("clumsies-{}-{}", user(), &hash[..28]));
    private_directory(&directory)?;
    Ok(directory.join("v1.sock"))
}

pub(super) struct Listener {
    socket: UnixListener,
    path: PathBuf,
}

impl Listener {
    /// The caller holds the exclusive instance lock before reclaiming an
    /// endpoint left by an interrupted process.
    pub fn bind(home: &Path) -> io::Result<Self> {
        let path = endpoint(home)?;
        match fs::symlink_metadata(&path) {
            Ok(m) if m.file_type().is_socket() && m.uid() == user() => fs::remove_file(&path)?,
            Ok(_) => return Err(io::Error::other("unexpected local endpoint")),
            Err(e) if e.kind() == io::ErrorKind::NotFound => {}
            Err(e) => return Err(e),
        }
        let socket = UnixListener::bind(&path)?;
        fs::set_permissions(&path, fs::Permissions::from_mode(0o600))?;
        Ok(Self { socket, path })
    }

    pub async fn accept(&mut self) -> io::Result<UnixStream> {
        loop {
            let (stream, _) = self.socket.accept().await?;
            if stream.peer_cred().is_ok_and(|p| p.uid() == user()) {
                return Ok(stream);
            }
        }
    }
}

impl Drop for Listener {
    fn drop(&mut self) {
        let _ = fs::remove_file(&self.path);
    }
}

pub(super) async fn connect(home: &Path) -> io::Result<UnixStream> {
    let stream = UnixStream::connect(endpoint(home)?).await?;
    if stream.peer_cred()?.uid() != user() {
        return Err(io::Error::from(io::ErrorKind::PermissionDenied));
    }
    Ok(stream)
}
