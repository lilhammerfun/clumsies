//! Use one complete SystemOne configuration. A process overriding the URL
//! must never receive the bearer token for a different recipient on disk.
use super::{Endpoint, Error, Result, SystemOneMode};
use std::{collections::BTreeMap, ffi::OsString, time::Duration};

const FIELDS: [&str; 4] = ["URL", "MODEL", "MODE", "API_KEY"];
type Settings = BTreeMap<String, String>;

pub(super) fn configured(
    env: impl Fn(&str) -> Option<OsString>,
) -> (Option<Endpoint>, SystemOneMode) {
    load(env).and_then(endpoint).unwrap_or_else(|_| {
        // Configuration errors must not expose credentials or block local recall.
        tracing::warn!("Invalid SystemOne configuration. Using local feedback rules.");
        (None, SystemOneMode::Inline)
    })
}

fn endpoint(settings: Settings) -> Result<(Option<Endpoint>, SystemOneMode)> {
    let (mode, timeout, connect) = match settings.get("MODE").map(String::as_str) {
        Some("background") => (
            SystemOneMode::Background,
            Duration::from_secs(45),
            Some(Duration::from_secs(12)),
        ),
        None | Some("inline" | "") => (SystemOneMode::Inline, Duration::from_millis(120), None),
        _ => return Err(Error::Integrity),
    };
    let judge = Endpoint::configured(|key| settings.get(key).cloned(), timeout, connect)?;
    Ok((judge, mode))
}

fn load(env: impl Fn(&str) -> Option<OsString>) -> Result<Settings> {
    let mut settings = Settings::new();
    for key in FIELDS {
        if let Some(value) = env(&format!("CLUMSIES_SYSTEMONE_{key}")) {
            settings.insert(
                key.into(),
                value.into_string().map_err(|_| Error::Integrity)?,
            );
        }
    }
    #[cfg(unix)]
    if settings.is_empty()
        && env("CLUMSIES_HOME").is_none()
        && env("CLUMSIES_PREVIEW_HOME").is_none()
        && env("CLUMSIES_CREDENTIAL_FILE").is_none()
        && let Some(home) = env("HOME")
    {
        return private_file(std::path::Path::new(&home));
    }
    Ok(settings)
}

#[cfg(unix)]
fn private_file(home: &std::path::Path) -> Result<Settings> {
    use std::{
        fs,
        io::{ErrorKind, Read},
        os::unix::fs::MetadataExt,
    };

    const MAX_BYTES: u64 = 16 * 1024;
    if !home.is_absolute() {
        return Err(Error::Denied);
    }
    let dir = home.join(".config/clumsies");
    let path = dir.join("systemone.env");
    let before = match fs::symlink_metadata(&path) {
        Ok(meta) => meta,
        Err(e) if e.kind() == ErrorKind::NotFound => return Ok(Settings::new()),
        Err(e) => return Err(e.into()),
    };
    let owner = fs::metadata(home)?.uid();
    for parent in [home.join(".config"), dir] {
        let meta = fs::symlink_metadata(parent)?;
        if !meta.is_dir() || meta.uid() != owner || meta.mode() & 0o022 != 0 {
            return Err(Error::Denied);
        }
    }
    if !before.is_file() || before.uid() != owner || before.mode() & 0o077 != 0 {
        return Err(Error::Denied);
    }
    let file = fs::File::open(path)?;
    let meta = file.metadata()?;
    if (meta.dev(), meta.ino()) != (before.dev(), before.ino()) || meta.len() > MAX_BYTES {
        return Err(Error::Denied);
    }
    let mut text = String::new();
    if file.take(MAX_BYTES + 1).read_to_string(&mut text)? as u64 > MAX_BYTES {
        return Err(Error::Integrity);
    }
    parse(&text)
}

#[cfg(unix)]
fn parse(text: &str) -> Result<Settings> {
    let mut settings = Settings::new();
    for line in text.lines().map(str::trim) {
        if line.is_empty() || line.starts_with('#') {
            continue;
        }
        // Only literal assignments, with optional export for existing shell files.
        let (name, raw) = line
            .strip_prefix("export ")
            .unwrap_or(line)
            .trim_start()
            .split_once('=')
            .ok_or(Error::Integrity)?;
        let key = name
            .strip_prefix("CLUMSIES_SYSTEMONE_")
            .filter(|key| FIELDS.contains(key))
            .ok_or(Error::Integrity)?;
        let value = match raw.chars().next() {
            Some(quote @ ('\'' | '"')) => raw[1..].strip_suffix(quote).ok_or(Error::Integrity)?,
            _ => raw,
        };
        if value.chars().any(char::is_whitespace)
            || value.contains(['\'', '"', '$', '`', ';', '\0'])
            || settings.insert(key.into(), value.into()).is_some()
        {
            return Err(Error::Integrity);
        }
    }
    Ok(settings)
}

#[cfg(all(test, unix))]
mod tests {
    use super::*;
    use std::{
        fs,
        os::unix::fs::{PermissionsExt, symlink},
        path::PathBuf,
    };

    const SAMPLE: &str = "# Personal feedback service\n\
        export CLUMSIES_SYSTEMONE_URL=https://example.org/api\n\
        export CLUMSIES_SYSTEMONE_MODEL='sample:cpu'\n\
        export CLUMSIES_SYSTEMONE_MODE=background\n\
        export CLUMSIES_SYSTEMONE_API_KEY=private-test-token\n";

    fn fixture() -> (tempfile::TempDir, PathBuf) {
        let home = tempfile::tempdir().unwrap();
        let dir = home.path().join(".config/clumsies");
        fs::create_dir_all(&dir).unwrap();
        let path = dir.join("systemone.env");
        fs::write(&path, SAMPLE).unwrap();
        fs::set_permissions(&path, fs::Permissions::from_mode(0o600)).unwrap();
        (home, path)
    }

    fn read(home: &tempfile::TempDir, vars: &[(&str, &str)]) -> (Option<Endpoint>, SystemOneMode) {
        configured(|key| {
            if key == "HOME" {
                return Some(home.path().into());
            }
            vars.iter()
                .find(|(name, _)| *name == key)
                .map(|(_, value)| value.into())
        })
    }

    #[test]
    fn private_settings_support_desktop_launch_without_shell_variables() {
        let (home, _) = fixture();
        let (judge, mode) = read(&home, &[]);
        let judge = judge.unwrap();
        assert_eq!(mode, SystemOneMode::Background);
        assert_eq!(judge.url.as_str(), "https://example.org/api");
        assert_eq!(judge.model.as_deref(), Some("sample:cpu"));
        assert_eq!(judge.api_key.as_deref(), Some("private-test-token"));
    }

    #[test]
    fn explicit_settings_cannot_inherit_a_private_key_or_model() {
        let (home, _) = fixture();
        let (judge, mode) = read(
            &home,
            &[("CLUMSIES_SYSTEMONE_URL", "https://other.example.org")],
        );
        let judge = judge.unwrap();
        assert_eq!(judge.origin(), "https://other.example.org");
        assert_eq!(mode, SystemOneMode::Inline);
        assert!(judge.model.is_none() && judge.api_key.is_none());
        for (key, value) in [
            ("CLUMSIES_SYSTEMONE_URL", ""),
            ("CLUMSIES_SYSTEMONE_API_KEY", "other-token"),
            ("CLUMSIES_SYSTEMONE_MODEL", "other-model"),
            ("CLUMSIES_SYSTEMONE_MODE", "inline"),
            ("CLUMSIES_HOME", "/tmp/isolated"),
            ("CLUMSIES_PREVIEW_HOME", "/tmp/preview"),
            ("CLUMSIES_CREDENTIAL_FILE", "1"),
        ] {
            assert!(read(&home, &[(key, value)]).0.is_none(), "{key}");
        }
    }

    #[test]
    fn insecure_or_linked_files_are_never_used() {
        let (home, path) = fixture();
        fs::set_permissions(&path, fs::Permissions::from_mode(0o644)).unwrap();
        assert!(read(&home, &[]).0.is_none());
        fs::set_permissions(&path, fs::Permissions::from_mode(0o600)).unwrap();
        let other = path.with_extension("other");
        fs::rename(&path, &other).unwrap();
        symlink(&other, &path).unwrap();
        assert!(read(&home, &[]).0.is_none());
    }

    #[test]
    fn malformed_configuration_disables_only_the_optional_judge() {
        let (home, path) = fixture();
        for data in [
            format!("{SAMPLE}CLUMSIES_EXTRACTOR_URL=https://other.example.org"),
            format!("{SAMPLE}CLUMSIES_SYSTEMONE_URL=https://other.example.org"),
            format!("{SAMPLE}echo test"),
            SAMPLE.replace("background", "unknown"),
            SAMPLE.replace("https:", "http:"),
            SAMPLE.replace("private-test-token", "$(echo hello)"),
            format!("{SAMPLE}#{}", "x".repeat(16384)),
        ] {
            fs::write(&path, data).unwrap();
            assert!(read(&home, &[]).0.is_none());
        }
        fs::remove_file(&path).unwrap();
        assert!(read(&home, &[]).0.is_none());
    }
}
