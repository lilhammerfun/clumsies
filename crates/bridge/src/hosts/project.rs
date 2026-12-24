//! Derive a project clue locally. Never send a checkout path, remote URL,
//! credential, branch name or configuration file across the IPC boundary.
use clumsies_memory::{stable_id, world::Entity};
use serde_json::Value;
use std::{
    fs,
    io::Read,
    path::{Path, PathBuf},
};

fn named(name: &str) -> Option<Entity> {
    let project = Entity::project(name);
    project.validate_project().ok().map(|()| project)
}

/// HTTPS, SSH and scp-style origins of the same repository share an identity.
/// Neither userinfo nor URL parameters contribute to it.
fn remote(raw: &str) -> Option<Entity> {
    let clean = raw
        .trim()
        .trim_matches('"')
        .split(['?', '#'])
        .next()?
        .trim_end_matches('/');
    let (host, repository) = if let Some((scheme, rest)) = clean.split_once("://") {
        if !matches!(scheme, "https" | "http" | "ssh" | "git") {
            return None;
        }
        let (authority, path) = rest.split_once('/')?;
        (authority.rsplit('@').next()?, path)
    } else {
        let (authority, path) = clean.split_once(':')?;
        if authority.contains(['/', '\\']) || authority.len() < 2 {
            return None;
        }
        (authority.rsplit('@').next()?, path)
    };
    let repo = repository
        .strip_suffix(".git")
        .unwrap_or(repository)
        .trim_matches('/');
    if host.is_empty() || repo.is_empty() || repo.contains('@') {
        return None;
    }
    let mut project = named(repo.rsplit('/').next()?)?;
    project.identity = Some(stable_id("git-origin", &[&host.to_lowercase(), repo]));
    Some(project)
}

fn small_file(file: &Path, limit: u64) -> Option<String> {
    let meta = fs::symlink_metadata(file).ok()?;
    if !meta.is_file() || meta.len() > limit {
        return None;
    }
    let mut s = String::new();
    fs::File::open(file)
        .ok()?
        .take(limit)
        .read_to_string(&mut s)
        .ok()?;
    Some(s)
}

fn origin(dot_git: &Path) -> Option<Entity> {
    let config = small_file(&dot_git.join("config"), 131072)?;
    let mut in_origin = false;
    for line in config.lines().map(str::trim) {
        if line.starts_with('[') {
            in_origin = line.eq_ignore_ascii_case("[remote \"origin\"]");
        }
        if in_origin
            && let Some((key, value)) = line.split_once('=')
            && key.trim().eq_ignore_ascii_case("url")
        {
            return remote(value);
        }
    }
    None
}

/// Linked worktrees point to the same common Git directory.
fn common_dir(root: &Path) -> Option<PathBuf> {
    let git = root.join(".git");
    let metadata = fs::symlink_metadata(&git).ok()?;
    if metadata.is_dir() {
        return Some(git);
    }
    let pointer = small_file(&git, 4096)?;
    let git = root
        .join(pointer.trim().strip_prefix("gitdir: ")?)
        .canonicalize()
        .ok()?;
    let common = small_file(&git.join("commondir"), 4096)?;
    let shared = git.join(common.trim()).canonicalize().ok()?;
    (shared.file_name()? == ".git" && git.starts_with(shared.join("worktrees"))).then_some(shared)
}

fn directory(path: &str) -> Option<Entity> {
    let path = path.trim_end_matches(['/', '\\']);
    let (parent, name) = path.rsplit_once(['/', '\\'])?;
    if parent.is_empty()
        || parent.ends_with("/Users")
        || parent.ends_with("\\Users")
        || parent.ends_with("/home")
        || name.starts_with('.')
        || matches!(name, "Desktop" | "Documents" | "Downloads" | "tmp")
    {
        return None;
    }
    let mut project = named(name)?;
    project.identity = Some(stable_id("workspace-folder", &[path]));
    Some(project)
}

pub(super) fn live(payload: &Value) -> Option<Entity> {
    if let Some(p) = declared(payload) {
        return Some(p);
    }
    let path = Path::new(payload["cwd"].as_str()?);
    if !path.is_absolute() {
        return None;
    }
    let canonical = path.canonicalize().unwrap_or_else(|_| path.to_owned());
    for ancestor in canonical.ancestors().take(64) {
        if let Some(git) = common_dir(ancestor) {
            return origin(&git).or_else(|| directory(git.parent()?.to_str()?));
        }
    }
    if dirs::home_dir().as_ref() == Some(&canonical) {
        return None;
    }
    directory(canonical.to_str()?)
}

pub(crate) fn declared(payload: &Value) -> Option<Entity> {
    payload["project_name"]
        .as_str()
        .or_else(|| payload["project"].as_str())
        .and_then(named)
        .or_else(|| payload["git"]["repository_url"].as_str().and_then(remote))
}

/// An imported JSONL file must not direct filesystem reads.
pub(crate) fn imported(payload: &Value) -> Option<Entity> {
    declared(payload).or_else(|| directory(payload["cwd"].as_str()?))
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;
    #[test]
    fn worktrees_subfolders_and_redacted_remotes() {
        let repo = tempfile::tempdir().unwrap();
        let main = repo.path().join("main");
        let linked = repo.path().join("branch");
        let git = main.join(".git");
        let tree = git.join("worktrees/branch");
        fs::create_dir_all(&tree).unwrap();
        fs::create_dir_all(linked.join("src")).unwrap();
        fs::write(linked.join(".git"), format!("gitdir: {}\n", tree.display())).unwrap();
        fs::write(tree.join("commondir"), "../..\n").unwrap();
        let local = live(&json!({"cwd":main})).unwrap();
        assert_eq!(live(&json!({"cwd":linked.join("src")})), Some(local));
        fs::write(git.join("config"),"[remote \"origin\"]\n url = https://owner:secret@example.com/team/demo.git?token=value\n").unwrap();
        let entity = live(&json!({"cwd":linked})).unwrap();
        assert_eq!(entity, remote("git@example.com:team/demo.git").unwrap());
        assert_ne!(
            entity.id(),
            remote("git@example.com:another/demo.git").unwrap().id()
        );
        assert_eq!(entity.name, "demo");
        let wire = serde_json::to_string(&entity).unwrap();
        for never in ["team", "secret", "token", "owner", "example.com", "/"] {
            assert!(!wire.contains(never));
        }
        assert!(imported(&json!({"cwd":"/Users/private-user"})).is_none());
    }
}
