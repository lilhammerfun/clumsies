//! Session tokens stay in the daemon and never enter desktop state.
use clumsies_memory::Id;
use std::{fmt, path::Path, sync::Arc};

use serde::{Deserialize, Serialize};
use thiserror::Error;

#[derive(Clone, Deserialize, Serialize, PartialEq, Eq)]
pub struct ServerCredentials {
    pub server_url: String,
    pub access_token: String,
    pub account: Id,
    pub username: String,
    pub expires_at: i64,
}

impl fmt::Debug for ServerCredentials {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        formatter
            .debug_struct("ServerCredentials")
            .field("server_url", &self.server_url)
            .field("access_token", &"[REDACTED]")
            .finish()
    }
}

pub trait CredentialStore: Send + Sync {
    fn load(&self) -> Result<Option<ServerCredentials>, CredentialStoreError>;
    fn replace(&self, credentials: &ServerCredentials) -> Result<(), CredentialStoreError>;
    fn clear(&self) -> Result<(), CredentialStoreError>;
}

#[derive(Debug, Error)]
#[error("{message}")]
pub struct CredentialStoreError {
    message: String,
}

impl CredentialStoreError {
    pub fn new(message: impl Into<String>) -> Self {
        Self {
            message: message.into(),
        }
    }
}

pub fn for_root(root: &Path) -> Arc<dyn CredentialStore> {
    #[cfg(target_os = "macos")]
    if std::env::var_os("CLUMSIES_HOME").is_some()
        && std::env::var("CLUMSIES_CREDENTIAL_FILE").as_deref() == Ok("1")
    {
        return Arc::new(FileStore(root.join("credentials.json")));
    }
    #[cfg(any(windows, target_os = "macos"))]
    return Arc::new(SystemCredentialStore::personal(root));
    #[cfg(all(unix, not(target_os = "macos")))]
    Arc::new(FileStore(root.join("credentials.json")))
}

#[cfg(any(windows, target_os = "macos"))]
struct SystemCredentialStore {
    service: String,
    account: String,
}

#[cfg(any(windows, target_os = "macos"))]
impl SystemCredentialStore {
    fn personal(root: &Path) -> Self {
        let scope = clumsies_memory::stable_id("credential", &[&root.to_string_lossy()]);
        Self {
            service: format!("ai.clumsies.personal.{scope}"),
            account: "personal-session".into(),
        }
    }
}

#[cfg(target_os = "macos")]
impl CredentialStore for SystemCredentialStore {
    fn load(&self) -> Result<Option<ServerCredentials>, CredentialStoreError> {
        use security_framework::passwords::get_generic_password;
        use security_framework_sys::base::errSecItemNotFound;

        let bytes = match get_generic_password(&self.service, &self.account) {
            Ok(bytes) => bytes,
            Err(error) if error.code() == errSecItemNotFound => return Ok(None),
            Err(error) => {
                return Err(CredentialStoreError::new(format!(
                    "failed to read the macOS Keychain item: {error}"
                )));
            }
        };
        serde_json::from_slice(&bytes).map(Some).map_err(|error| {
            CredentialStoreError::new(format!(
                "the macOS Keychain item contains invalid credentials: {error}"
            ))
        })
    }

    fn replace(&self, credentials: &ServerCredentials) -> Result<(), CredentialStoreError> {
        use security_framework::passwords::set_generic_password;

        let bytes = serde_json::to_vec(credentials).map_err(|error| {
            CredentialStoreError::new(format!("failed to encode Server credentials: {error}"))
        })?;
        set_generic_password(&self.service, &self.account, &bytes).map_err(|error| {
            CredentialStoreError::new(format!("failed to update the macOS Keychain item: {error}"))
        })
    }

    fn clear(&self) -> Result<(), CredentialStoreError> {
        use security_framework::passwords::delete_generic_password;
        use security_framework_sys::base::errSecItemNotFound;

        match delete_generic_password(&self.service, &self.account) {
            Ok(()) => Ok(()),
            Err(error) if error.code() == errSecItemNotFound => Ok(()),
            Err(error) => Err(CredentialStoreError::new(format!(
                "failed to delete the macOS Keychain item: {error}"
            ))),
        }
    }
}

/// A token file for Linux and explicitly isolated Unix development roots.
#[cfg(unix)]
struct FileStore(std::path::PathBuf);

#[cfg(unix)]
impl CredentialStore for FileStore {
    fn load(&self) -> Result<Option<ServerCredentials>, CredentialStoreError> {
        match std::fs::read(&self.0) {
            Ok(bytes) => serde_json::from_slice(&bytes).map(Some).map_err(|error| {
                CredentialStoreError::new(format!(
                    "the credential file contains invalid credentials: {error}"
                ))
            }),
            Err(error) if error.kind() == std::io::ErrorKind::NotFound => Ok(None),
            Err(error) => Err(CredentialStoreError::new(format!(
                "failed to read the credential file: {error}"
            ))),
        }
    }

    fn replace(&self, credentials: &ServerCredentials) -> Result<(), CredentialStoreError> {
        let path = &self.0;
        let bytes = serde_json::to_vec(credentials).map_err(|error| {
            CredentialStoreError::new(format!("failed to encode Server credentials: {error}"))
        })?;
        let temporary = path.with_extension(format!("{}.tmp", Id::new_v4()));
        write_owner_only(&temporary, &bytes)?;
        std::fs::rename(&temporary, path).map_err(|error| {
            CredentialStoreError::new(format!("failed to store the credential file: {error}"))
        })
    }

    fn clear(&self) -> Result<(), CredentialStoreError> {
        match std::fs::remove_file(&self.0) {
            Ok(()) => Ok(()),
            Err(error) if error.kind() == std::io::ErrorKind::NotFound => Ok(()),
            Err(error) => Err(CredentialStoreError::new(format!(
                "failed to delete the credential file: {error}"
            ))),
        }
    }
}

#[cfg(unix)]
fn write_owner_only(path: &std::path::Path, bytes: &[u8]) -> Result<(), CredentialStoreError> {
    use std::io::Write as _;
    use std::os::unix::fs::OpenOptionsExt as _;

    let mut file = std::fs::OpenOptions::new()
        .write(true)
        .create_new(true)
        .mode(0o600)
        .open(path)
        .map_err(|error| {
            CredentialStoreError::new(format!("failed to create the credential file: {error}"))
        })?;
    file.write_all(bytes)
        .and_then(|_| file.sync_all())
        .map_err(|error| {
            CredentialStoreError::new(format!("failed to write the credential file: {error}"))
        })
}

#[cfg(windows)]
#[path = "credentials/windows.rs"]
mod windows;

#[cfg(test)]
mod tests {
    use super::ServerCredentials;

    #[test]
    fn credential_debug_output_redacts_secrets() {
        let credentials = ServerCredentials {
            server_url: "https://clumsies.example.com".to_owned(),
            access_token: "access-secret".to_owned(),
            account: uuid::Uuid::new_v4(),
            username: "test".into(),
            expires_at: 42,
        };

        let output = format!("{credentials:?}");

        assert!(output.contains("https://clumsies.example.com"));
        assert!(output.contains("[REDACTED]"));
        assert!(!output.contains("access-secret"));
    }
}

#[cfg(all(test, any(target_os = "macos", windows)))]
mod vault_tests {

    use super::{CredentialStore, ServerCredentials, SystemCredentialStore};
    use uuid::Uuid;

    #[test]
    #[ignore = "uses the operating system credential vault in a unique test scope"]
    fn personal_credential_round_trip() {
        let scope = tempfile::tempdir().unwrap();
        let store = SystemCredentialStore::personal(scope.path());
        assert_eq!(store.load().unwrap(), None);
        let cleanup = KeychainCleanup(&store);
        let credentials = ServerCredentials {
            server_url: "https://clumsies.example.com".to_owned(),
            access_token: "keychain-smoke-access".to_owned(),
            account: Uuid::new_v4(),
            username: "isolated".to_owned(),
            expires_at: 42,
        };

        store.replace(&credentials).unwrap();
        assert_eq!(store.load().unwrap(), Some(credentials));
        store.clear().unwrap();
        assert_eq!(store.load().unwrap(), None);

        drop(cleanup);
    }

    struct KeychainCleanup<'a>(&'a SystemCredentialStore);

    impl Drop for KeychainCleanup<'_> {
        fn drop(&mut self) {
            let _ = self.0.clear();
        }
    }
}
