//! Read reachable commit metadata, per-file changes and local HEAD events.
use std::collections::HashMap;
use std::path::Path;
use std::sync::Arc;

use super::{git, output, text, valid_oid};
use crate::model::{Action, Change, Commit, Event, Snapshot};

const COMMITS_PER_COMMAND: usize = 256;

#[derive(Clone, Copy)]
enum Detail {
    WithChanges,
    MetadataOnly,
}

pub(super) fn refresh(
    path: &Path,
    heads: &[String],
    previous: Option<&Snapshot>,
    shallow: bool,
    snapshot: &mut Snapshot,
) -> Result<(), ()> {
    let cached: HashMap<_, _> = previous
        .into_iter()
        .flat_map(|old| old.commits.iter())
        .map(|commit| (commit.oid.as_str(), commit))
        .collect();

    // Recheck reachability after a force push or a deleted ref, even when
    // all remaining objects are in the cache.
    let mut command = git(path);
    command.args(["rev-list", "--branches", "--remotes", "--tags"]);
    let reachable = output(command.args(heads).arg("--"))?;
    let ids = std::str::from_utf8(&reachable).map_err(|_| ())?;

    let history = Arc::make_mut(&mut snapshot.commits);
    let mut missing = Vec::new();
    for oid in ids.lines() {
        if !valid_oid(oid) {
            return Err(());
        }
        if let Some(&commit) = cached.get(oid) {
            history.push(commit.clone());
        } else {
            missing.push(oid);
        }
    }

    for batch in missing.chunks(COMMITS_PER_COMMAND) {
        let mut commits = match read_commits(path, batch, Detail::WithChanges, shallow) {
            Ok(commits) => commits,
            Err(()) => {
                // A partial clone may have all commits but lack the blobs
                // required by numstat. Never fetch them behind the user's back.
                snapshot.partial = true;
                read_commits(path, batch, Detail::MetadataOnly, shallow)?
            }
        };
        history.append(&mut commits);
    }
    Ok(())
}

fn read_commits(
    path: &Path,
    ids: &[&str],
    detail: Detail,
    shallow: bool,
) -> Result<Vec<Commit>, ()> {
    let mut command = git(path);
    if shallow {
        command.args(["-c", "log.showRoot=false"]);
    }
    command.args([
        "log",
        "--no-color",
        "--no-walk=unsorted",
        "--no-notes",
        "--no-decorate",
        "-z",
        "--format=%x00%H%x00%P%x00%at%x00%ae",
        "--no-ext-diff",
        "--no-textconv",
    ]);

    match detail {
        Detail::WithChanges => {
            command.args(["--numstat", "--find-renames=50%", "--diff-merges=off"]);
            // A shallow boundary is a synthetic root. Don't attribute the
            // entire tree to the author of the oldest retrieved commit.
            if !shallow {
                command.arg("--root");
            }
        }
        Detail::MetadataOnly => {
            command.arg("--no-patch");
        }
    }

    // Never substitute a working tree file for a missing historical blob.
    command.env("GIT_INDEX_FILE", "");
    let bytes = output(command.args(ids).arg("--"))?;
    LogFields { remaining: &bytes }.parse(ids)
}

// git log -z uses an empty field before each commit. Another empty field
// inside a numstat record signals a rename and two additional paths.
struct LogFields<'a> {
    remaining: &'a [u8],
}

impl<'a> LogFields<'a> {
    fn field(&mut self) -> Result<&'a [u8], ()> {
        let end = self
            .remaining
            .iter()
            .position(|&byte| byte == 0)
            .ok_or(())?;
        let (value, rest) = self.remaining.split_at(end);
        self.remaining = &rest[1..];
        Ok(value)
    }

    fn parse(mut self, ids: &[&str]) -> Result<Vec<Commit>, ()> {
        let mut commits = Vec::<Commit>::with_capacity(ids.len());
        while !self.remaining.is_empty() {
            let record = self.field()?;
            if record.is_empty() {
                let expected = ids.get(commits.len()).ok_or(())?;
                commits.push(self.commit(expected)?);
            } else {
                let commit = commits.last_mut().ok_or(())?;
                commit.files.push(self.change(record)?);
            }
        }

        if commits.len() != ids.len() {
            return Err(());
        }
        Ok(commits)
    }

    fn commit(&mut self, expected: &str) -> Result<Commit, ()> {
        let oid = text(self.field()?);
        if oid != expected {
            return Err(());
        }

        let parents = self.field()?;
        let time = text(self.field()?).parse().map_err(|_| ())?;
        let email = text(self.field()?);
        Ok(Commit {
            oid,
            email,
            time,
            merge: parents.contains(&b' '),
            files: Vec::new(),
        })
    }

    fn change(&mut self, record: &[u8]) -> Result<Change, ()> {
        let mut fields = record.trim_ascii_start().splitn(3, |&byte| byte == b'\t');
        let added = fields.next().ok_or(())?;
        let deleted = fields.next().ok_or(())?;
        let mut name = fields.next().ok_or(())?;
        if name.is_empty() {
            let _old_name = self.field()?;
            name = self.field()?;
        }

        let binary = added == b"-" && deleted == b"-";
        let (added, deleted) = if binary {
            (0, 0)
        } else {
            let added = text(added).parse().map_err(|_| ())?;
            let deleted = text(deleted).parse().map_err(|_| ())?;
            (added, deleted)
        };

        Ok(Change {
            path: text(name),
            added,
            deleted,
            binary,
        })
    }
}

pub(super) fn reflog(path: &Path, snapshot: &mut Snapshot) -> Result<(), ()> {
    let bytes = output(git(path).args([
        "log",
        "--no-color",
        "-g",
        "--no-patch",
        "--no-notes",
        "--date=unix",
        "-z",
        "--format=%gD%x00%ge%x00%gs",
        "HEAD",
        "--",
    ]))?;

    let mut fields = bytes.split(|&byte| byte == 0);
    while let Some(selector) = fields.next().filter(|field| !field.is_empty()) {
        let time = event_time(selector)?;
        let email = fields.next().ok_or(())?;
        let message = fields.next().ok_or(())?;

        // Coverage includes entries we don't display as actions.
        let (first, last) = snapshot.reflog_range.get_or_insert((time, time));
        *first = (*first).min(time);
        *last = (*last).max(time);

        let Some(kind) = action(message) else {
            continue;
        };
        snapshot.events.push(Event {
            time,
            email: text(email),
            kind,
            worktree: path.to_owned(),
        });
    }
    Ok(())
}

fn event_time(selector: &[u8]) -> Result<i64, ()> {
    let selector = text(selector);
    let timestamp = selector
        .strip_prefix("HEAD@{")
        .and_then(|value| value.strip_suffix('}'))
        .ok_or(())?;
    timestamp.parse().map_err(|_| ())
}

fn action(message: &[u8]) -> Option<Action> {
    if message.starts_with(b"checkout: ") {
        return Some(Action::Checkout);
    }
    if message.starts_with(b"reset: ") {
        return Some(Action::Reset);
    }

    let finished = message.starts_with(b"rebase (finish): ")
        || message.starts_with(b"rebase -i (finish): ")
        || message.starts_with(b"rebase finished: ");
    finished.then_some(Action::Rebase)
}
