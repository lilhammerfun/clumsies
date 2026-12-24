//! Local, current-user-only named pipes. The JSON contract is shared with Unix.
use super::{Path, io};
use sha2::{Digest, Sha256};
use tokio::net::windows::named_pipe::NamedPipeClient;
use tokio::net::windows::named_pipe::{ClientOptions, NamedPipeServer, ServerOptions};
use windows_sys::Win32::{
    Foundation::{CloseHandle, ERROR_PIPE_BUSY, LocalFree},
    Security::{
        Authorization::{
            ConvertSidToStringSidW, ConvertStringSecurityDescriptorToSecurityDescriptorW,
        },
        GetTokenInformation, SECURITY_ATTRIBUTES, TOKEN_QUERY, TOKEN_USER, TokenUser,
    },
    System::Threading::{GetCurrentProcess, OpenProcessToken},
};

fn io_error(error: impl std::fmt::Display) -> io::Error {
    io::Error::other(error.to_string())
}

pub(super) fn spawn_daemon(daemon: &Path) -> io::Result<()> {
    use std::{os::windows::ffi::OsStrExt, ptr};
    use windows_sys::Win32::System::Threading::{
        CREATE_NO_WINDOW, CreateProcessW, PROCESS_INFORMATION, STARTUPINFOW,
    };

    // A long-lived daemon must not keep the calling hook's output pipes open.
    // Redirecting stdio alone still passes other inheritable handles on Windows.
    let path: Vec<_> = daemon.as_os_str().encode_wide().chain(Some(0)).collect();
    let startup = STARTUPINFOW {
        cb: size_of::<STARTUPINFOW>() as u32,
        ..Default::default()
    };
    let mut process = PROCESS_INFORMATION::default();
    // SAFETY: The absolute sibling path is NUL terminated. The process uses the
    // caller's environment, no inherited handles and no command-line arguments.
    // On success both returned handles belong to this caller.
    unsafe {
        if CreateProcessW(
            path.as_ptr(),
            ptr::null_mut(),
            ptr::null(),
            ptr::null(),
            0,
            CREATE_NO_WINDOW,
            ptr::null(),
            ptr::null(),
            &startup,
            &mut process,
        ) == 0
        {
            return Err(io::Error::last_os_error());
        }
        CloseHandle(process.hThread);
        CloseHandle(process.hProcess);
    }
    Ok(())
}

fn current_sid() -> Result<String, io::Error> {
    // Token buffers use usize elements to preserve TOKEN_USER's pointer alignment.
    // SAFETY: TOKEN_USER is read from a correctly aligned process-token buffer.
    // The process handle and the converted SID are released by their owning APIs.
    unsafe {
        let mut token = std::ptr::null_mut();
        if OpenProcessToken(GetCurrentProcess(), TOKEN_QUERY, &mut token) == 0 {
            return Err(io_error(std::io::Error::last_os_error()));
        }
        let mut bytes = 0;
        GetTokenInformation(token, TokenUser, std::ptr::null_mut(), 0, &mut bytes);
        let mut buffer = vec![0usize; (bytes as usize).div_ceil(std::mem::size_of::<usize>())];
        let ok = GetTokenInformation(
            token,
            TokenUser,
            buffer.as_mut_ptr().cast(),
            bytes,
            &mut bytes,
        );
        let error = std::io::Error::last_os_error();
        CloseHandle(token);
        if ok == 0 {
            return Err(io_error(error));
        }
        let user = &*buffer.as_ptr().cast::<TOKEN_USER>();
        let mut sid = std::ptr::null_mut();
        if ConvertSidToStringSidW(user.User.Sid, &mut sid) == 0 {
            return Err(io_error(std::io::Error::last_os_error()));
        }
        let mut length = 0;
        while *sid.add(length) != 0 {
            length += 1;
        }
        let result = String::from_utf16_lossy(std::slice::from_raw_parts(sid, length));
        LocalFree(sid.cast());
        Ok(result)
    }
}

fn endpoint(root: &Path) -> Result<String, io::Error> {
    let identity = format!("{}:{}:{}", current_sid()?, root.display(), "personal-v1");
    Ok(format!(
        r"\\.\pipe\clumsies-{:x}",
        Sha256::digest(identity.as_bytes())
    ))
}

fn listener(name: &str, first: bool) -> Result<NamedPipeServer, io::Error> {
    let sddl: Vec<u16> = format!("D:P(A;;GA;;;{})", current_sid()?)
        .encode_utf16()
        .chain(Some(0))
        .collect();
    // SAFETY: the NUL-terminated SDDL and descriptor live through creation.
    // The pipe takes a copy before LocalFree releases the descriptor.
    unsafe {
        let mut descriptor = std::ptr::null_mut();
        if ConvertStringSecurityDescriptorToSecurityDescriptorW(
            sddl.as_ptr(),
            1,
            &mut descriptor,
            std::ptr::null_mut(),
        ) == 0
        {
            return Err(io_error(std::io::Error::last_os_error()));
        }
        let attributes = SECURITY_ATTRIBUTES {
            nLength: std::mem::size_of::<SECURITY_ATTRIBUTES>() as u32,
            lpSecurityDescriptor: descriptor,
            bInheritHandle: 0,
        };
        let result = ServerOptions::new()
            .first_pipe_instance(first)
            .reject_remote_clients(true)
            .create_with_security_attributes_raw(
                name,
                (&attributes as *const SECURITY_ATTRIBUTES)
                    .cast_mut()
                    .cast(),
            );
        LocalFree(descriptor);
        result.map_err(io_error)
    }
}

pub(super) fn private_directory(path: &Path) -> io::Result<()> {
    std::fs::create_dir_all(path)?;
    if !std::fs::symlink_metadata(path)?.is_dir() {
        return Err(io::Error::from(io::ErrorKind::PermissionDenied));
    }
    Ok(())
}

pub(super) struct Listener {
    name: String,
    pipe: NamedPipeServer,
}
impl Listener {
    pub fn bind(home: &Path) -> io::Result<Self> {
        let name = endpoint(home)?;
        let pipe = listener(&name, true)?;
        Ok(Self { name, pipe })
    }

    pub async fn accept(&mut self) -> io::Result<NamedPipeServer> {
        self.pipe.connect().await?;
        let next = listener(&self.name, false)?;
        Ok(std::mem::replace(&mut self.pipe, next))
    }
}

pub(super) async fn connect(home: &Path) -> io::Result<NamedPipeClient> {
    let name = endpoint(home)?;
    loop {
        match ClientOptions::new().open(&name) {
            Err(e) if e.raw_os_error() == Some(ERROR_PIPE_BUSY as i32) => {
                tokio::time::sleep(std::time::Duration::from_millis(20)).await;
            }
            result => return result,
        }
    }
}
