//! Read-only inspection of local Git object databases and per-worktree HEAD logs.
mod history;
pub mod patch;

use crate::model::{Repo, Snapshot};
use sha2::{Digest, Sha256};
use std::collections::{BTreeMap, HashSet};
use std::ffi::OsStr;
use std::fs;
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};

const SUBJECT_CHARS: usize = 500;
const GIT_ENV_PREFIX: &[u8] = b"GIT_";

// Keep Git's identity configuration, but don't inherit overrides for object
// databases, tracing, helpers, alternate indexes, or the user's active repo.
fn git(path: &Path) -> Command {
    let mut cmd = Command::new("git");
    for (name, _) in std::env::vars_os() {
        let is_git_override = name
            .as_encoded_bytes()
            .get(..GIT_ENV_PREFIX.len())
            .is_some_and(|prefix| prefix.eq_ignore_ascii_case(GIT_ENV_PREFIX));
        if is_git_override {
            cmd.env_remove(name);
        }
    }

    cmd.current_dir(path)
        .stdin(Stdio::null())
        .stderr(Stdio::null())
        .env("LC_ALL", "C")
        .env("GIT_ALLOW_PROTOCOL", "")
        .env("GIT_TERMINAL_PROMPT", "0")
        .env("GIT_NO_LAZY_FETCH", "1")
        .env("GIT_NO_REPLACE_OBJECTS", "1")
        .env("GIT_OPTIONAL_LOCKS", "0");

    cmd.args([
        "--no-pager",
        "-c",
        "core.hooksPath=/dev/null",
        "-c",
        "core.fsmonitor=false",
        "-c",
        "log.showSignature=false",
        "-c",
        "color.ui=false",
    ]);
    if let Some(parent) = path.parent() {
        cmd.env("GIT_CEILING_DIRECTORIES", parent);
    }

    cmd
}

fn output(cmd: &mut Command) -> Result<Vec<u8>, ()> {
    let result = cmd.output().map_err(|_| ())?;
    if !result.status.success() {
        return Err(());
    }

    Ok(result.stdout)
}

fn text(bytes: &[u8]) -> String {
    String::from_utf8_lossy(bytes)
        .chars()
        .map(|c| if c.is_control() { '�' } else { c })
        .collect()
}

fn valid_oid(oid: &str) -> bool {
    matches!(oid.len(), 40 | 64) && oid.bytes().all(|c| c.is_ascii_hexdigit())
}

pub fn common_dir(path: &Path) -> Result<PathBuf, ()> {
    let args = ["rev-parse", "--path-format=absolute", "--git-common-dir"];
    let bytes = output(git(path).args(args))?;
    let line = std::str::from_utf8(&bytes).map_err(|_| ())?;
    let dir = line.strip_suffix('\n').ok_or(())?;

    fs::canonicalize(dir.strip_suffix('\r').unwrap_or(dir)).map_err(|_| ())
}

#[derive(Default)]
struct Discovery {
    pending: Vec<PathBuf>,
    repos: BTreeMap<PathBuf, Repo>,
    errors: usize,
}

/// Group linked worktrees by common dir but retain each path for folder filters.
pub fn discover(roots: &[PathBuf], excluded: &[PathBuf]) -> (Vec<Repo>, usize) {
    let excluded: Vec<_> = excluded
        .iter()
        .map(|path| path.canonicalize().unwrap_or_else(|_| path.clone()))
        .collect();
    let mut scan = Discovery::default();
    for root in roots {
        if root.is_symlink() {
            continue;
        }
        match root.canonicalize() {
            Ok(path) if path.is_dir() => scan.pending.push(path),
            _ => scan.errors += 1,
        }
    }

    let mut seen = HashSet::new();
    while let Some(path) = scan.pending.pop() {
        let is_excluded = excluded.iter().any(|root| path.starts_with(root));
        if is_excluded || !seen.insert(path.clone()) {
            continue;
        }
        scan.visit(&path);
    }

    for repo in scan.repos.values_mut() {
        repo.paths.sort();
        repo.emails.sort();
    }
    let mut repos: Vec<_> = scan.repos.into_values().collect();
    repos.sort_by(|a, b| a.paths.cmp(&b.paths));
    (repos, scan.errors)
}

impl Discovery {
    fn visit(&mut self, path: &Path) {
        let Ok(entries) = fs::read_dir(path) else {
            self.errors += 1;
            return;
        };

        for entry in entries {
            let Ok(entry) = entry else {
                self.errors += 1;
                continue;
            };
            let Ok(kind) = entry.file_type() else {
                self.errors += 1;
                continue;
            };

            let name = entry.file_name();
            if name == ".git" && (kind.is_dir() || kind.is_file()) {
                self.register_worktree(path);
            } else if kind.is_dir() && !skip_nested(&name) {
                self.pending.push(entry.path());
            }
        }
    }

    fn register_worktree(&mut self, path: &Path) {
        let Ok(common) = common_dir(path) else {
            self.errors += 1;
            return;
        };
        let repo = self.repos.entry(common.clone()).or_insert_with(|| Repo {
            common,
            ..Repo::default()
        });
        repo.paths.push(path.to_owned());

        let Ok(bytes) = output(git(path).args(["config", "--get", "user.email"])) else {
            return;
        };
        let email = text(bytes.trim_ascii());
        if !email.is_empty() && !repo.emails.contains(&email) {
            repo.emails.push(email);
        }
    }
}

fn skip_nested(name: &OsStr) -> bool {
    matches!(
        name.to_str(),
        Some("target" | "node_modules" | "dist" | "build" | ".venv" | "vendor")
    )
}

// A checkout need not point at a branch. An unborn branch has no object yet.
fn head(path: &Path) -> Result<Option<String>, ()> {
    let result = git(path)
        .args(["rev-parse", "--verify", "--quiet", "HEAD"])
        .output()
        .map_err(|_| ())?;
    match result.status.code() {
        Some(0) => {
            let oid = text(result.stdout.trim_ascii());
            if !valid_oid(&oid) {
                return Err(());
            }
            Ok(Some(oid))
        }
        Some(1) => Ok(None),
        _ => Err(()),
    }
}

pub fn scan(repo: &Repo, previous: Option<&Snapshot>) -> Result<Snapshot, ()> {
    let path = repo.paths.first().ok_or(())?;
    let depth = output(git(path).args(["rev-parse", "--is-shallow-repository"]))?;
    let shallow = depth.trim_ascii() == b"true";
    let mut snapshot = Snapshot {
        repo: repo.clone(),
        partial: shallow,
        ..Snapshot::default()
    };

    // Worktree events can change without moving any branch or tag.
    let heads = worktree_heads(repo, &mut snapshot)?;
    snapshot.signature = ref_signature(path, &heads)?;

    let reusable =
        previous.filter(|old| !shallow && !old.partial && old.repo.common == repo.common);
    if let Some(old) = reusable.filter(|old| old.signature == snapshot.signature) {
        snapshot.commits.clone_from(&old.commits);
        return Ok(snapshot);
    }

    history::refresh(path, &heads, reusable, shallow, &mut snapshot)?;
    Ok(snapshot)
}

fn worktree_heads(repo: &Repo, snapshot: &mut Snapshot) -> Result<Vec<String>, ()> {
    let mut heads = Vec::new();
    for worktree in &repo.paths {
        let Some(oid) = head(worktree)? else {
            continue;
        };
        heads.push(oid);
        if history::reflog(worktree, snapshot).is_err() {
            snapshot.partial = true;
        }
    }

    Ok(heads)
}

fn ref_signature(path: &Path, heads: &[String]) -> Result<String, ()> {
    let refs = output(git(path).args([
        "for-each-ref",
        "--format=%(objectname)",
        "refs/heads",
        "refs/remotes",
        "refs/tags",
    ]))?;

    let mut digest = Sha256::new();
    digest.update(refs);
    for oid in heads {
        digest.update(oid);
    }

    Ok(format!("{:x}", digest.finalize()))
}

/// Only read the subject when the user explicitly opens a commit.
pub fn subject(path: &Path, oid: &str) -> Option<String> {
    if !valid_oid(oid) {
        return None;
    }

    let bytes = output(git(path).args([
        "log",
        "--no-color",
        "-1",
        "--no-patch",
        "--no-notes",
        "--format=%s",
        oid,
        "--",
    ]))
    .ok()?;
    let subject = text(bytes.trim_ascii());
    Some(subject.chars().take(SUBJECT_CHARS).collect())
}

#[cfg(test)]
mod tests;
