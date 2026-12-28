//! `export --json`: daily totals for other local tools, such as the Limita app.
//!
//! The output holds counts and short repository names. Paths, addresses, commit
//! titles and hashes never leave this process, not even in error messages.

use std::collections::{BTreeMap, HashMap, HashSet};
use std::io::{self, IsTerminal, Read, Write};
use std::path::{Path, PathBuf};
use std::process::ExitCode;

use jiff::civil::Date;
use jiff::tz::TimeZone;
use jiff::{Timestamp, ToSpan, Zoned};
use serde::{Deserialize, Serialize};

use crate::app::Author;
use crate::model::{Filter, Period, Scope, Settings, Snapshot, Span};
use crate::vault::Vault;
use crate::{git, stats};

const VERSION: u32 = 1;
const WEEKS: i64 = 26;
const MAX_INPUT: u64 = 4 * 1024 * 1024;

// 2 is taken: every version answers an unknown command with it.
const NOT_CONFIGURED: u8 = 3;
const UNAVAILABLE: u8 = 4;

#[derive(Default, Deserialize)]
struct Request {
    #[serde(default)]
    directories: Vec<PathBuf>,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Serialize)]
struct Totals {
    commits: u64,
    added: u64,
    deleted: u64,
}

type Days = BTreeMap<Date, Totals>;

#[derive(Debug, Serialize)]
struct Project {
    id: usize,
    name: String,
    days: Days,
}

#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
struct Summary {
    version: u32,
    generated_at: Timestamp,
    partial: bool,
    days: Days,
    projects: Vec<Project>,
    /// Project ids in the order of the requested directories.
    directories: Vec<Option<usize>>,
}

#[derive(Debug, PartialEq)]
enum Failure {
    Input,
    NotConfigured,
    Unavailable,
}

pub fn run() -> ExitCode {
    std::panic::set_hook(Box::new(|_| eprintln!("Application error.")));

    let result = read_request().and_then(|request| {
        let (settings, cache) = saved_state(Vault::open_existing())?;
        Ok(export(&settings, &cache, &request.directories))
    });

    match result {
        Ok(summary) => print(&summary),
        Err(Failure::Input) => {
            eprintln!("Expected {{\"directories\": [...]}} on standard input.");
            ExitCode::FAILURE
        }
        Err(Failure::NotConfigured) => {
            eprintln!("Run limita in a terminal and choose folders first.");
            ExitCode::from(NOT_CONFIGURED)
        }
        Err(Failure::Unavailable) => {
            eprintln!("Storage is busy or unavailable. Is limita already open?");
            ExitCode::from(UNAVAILABLE)
        }
    }
}

fn print(summary: &Summary) -> ExitCode {
    let mut out = io::stdout().lock();
    let written = serde_json::to_writer(&mut out, summary)
        .map_err(io::Error::from)
        .and_then(|()| writeln!(out));

    if written.is_ok() {
        ExitCode::SUCCESS
    } else {
        ExitCode::FAILURE
    }
}

fn read_request() -> Result<Request, Failure> {
    let input = io::stdin();
    if input.is_terminal() {
        return Ok(Request::default());
    }

    let mut bytes = Vec::new();
    input
        .lock()
        .take(MAX_INPUT)
        .read_to_end(&mut bytes)
        .map_err(|_| Failure::Input)?;
    parse_request(&bytes)
}

fn parse_request(bytes: &[u8]) -> Result<Request, Failure> {
    if bytes.trim_ascii().is_empty() {
        return Ok(Request::default());
    }
    serde_json::from_slice(bytes).map_err(|_| Failure::Input)
}

/// Takes the vault by value: its lock must be gone before the slow Git scan, or a
/// terminal session started meanwhile could not open the storage.
fn saved_state(vault: Result<Option<Vault>, ()>) -> Result<(Settings, Vec<Snapshot>), Failure> {
    let vault = vault
        .map_err(|()| Failure::Unavailable)?
        .ok_or(Failure::NotConfigured)?;
    let settings = vault
        .settings()
        .map_err(|()| Failure::Unavailable)?
        .filter(|settings| !settings.roots.is_empty())
        .ok_or(Failure::NotConfigured)?;
    let snapshots = vault.load().map_err(|()| Failure::Unavailable)?;

    Ok((settings, snapshots))
}

fn export(settings: &Settings, cache: &[Snapshot], directories: &[PathBuf]) -> Summary {
    let (repos, unreadable) = git::discover(&settings.roots, &settings.excluded);
    let mut partial = unreadable > 0;
    let mut data = Vec::new();

    for repo in repos {
        let previous = cache.iter().find(|old| old.repo.common == repo.common);
        match git::scan(&repo, previous) {
            Ok(snapshot) => {
                partial |= snapshot.partial;
                data.push(snapshot);
            }
            Err(()) => partial = true,
        }
    }

    summarize(settings, &data, directories, partial)
}

fn summarize(
    settings: &Settings,
    data: &[Snapshot],
    directories: &[PathBuf],
    partial: bool,
) -> Summary {
    let today = Zoned::now().date();
    let filter = Filter {
        period: Period::Custom(Span {
            start: today.saturating_sub((WEEKS * 7 - 1).days()),
            end: today,
        }),
        scope: Scope::All,
        emails: Author::from_settings(settings).emails(&settings.profiles),
        all_files: settings.all_files,
    };

    let report = stats::report(data, &filter);
    let zone = TimeZone::system();
    let mut days = Days::new();
    let mut by_project: BTreeMap<usize, Days> = BTreeMap::new();

    for (repo, index) in report.rows {
        let commit = &data[repo].commits[index];
        let Ok(time) = Timestamp::from_second(commit.time) else {
            continue;
        };
        let day = zone.to_datetime(time).date();
        let (added, deleted) = commit
            .files
            .iter()
            .filter(|file| !file.binary && stats::include_file(&file.path, filter.all_files))
            .fold((0, 0), |sum, file| {
                (sum.0 + file.added, sum.1 + file.deleted)
            });

        let project = by_project.entry(repo).or_default();
        for totals in [
            days.entry(day).or_default(),
            project.entry(day).or_default(),
        ] {
            totals.commits += 1;
            totals.added += added;
            totals.deleted += deleted;
        }
    }

    // A project without commits still needs a name when a directory points at it.
    let directories: Vec<_> = directories
        .iter()
        .map(|directory| owner(directory, data))
        .collect();
    for &id in directories.iter().flatten() {
        by_project.entry(id).or_default();
    }

    Summary {
        version: VERSION,
        generated_at: whole_seconds(Timestamp::now()),
        partial,
        days,
        projects: named(by_project, data),
        directories,
    }
}

/// Fractions of a second trip up strict ISO 8601 parsers.
fn whole_seconds(time: Timestamp) -> Timestamp {
    Timestamp::from_second(time.as_second()).unwrap_or(time)
}

fn named(projects: BTreeMap<usize, Days>, data: &[Snapshot]) -> Vec<Project> {
    let taken: HashSet<_> = projects.keys().map(|&id| data[id].repo.name()).collect();
    let mut seen: HashMap<String, usize> = HashMap::new();

    projects
        .into_iter()
        .map(|(id, days)| {
            let base = data[id].repo.name();
            let count = seen.entry(base.clone()).or_default();
            *count += 1;

            let mut name = base.clone();
            while *count > 1 {
                name = format!("{base} ({count})");
                if !taken.contains(&name) {
                    break;
                }
                *count += 1;
            }
            Project { id, name, days }
        })
        .collect()
}

/// The project a session's working directory belongs to: the innermost checkout that
/// contains it, or the repository a linked worktree outside the chosen folders shares.
fn owner(directory: &Path, data: &[Snapshot]) -> Option<usize> {
    if !directory.is_absolute() {
        return None;
    }

    let directory = resolve(directory);
    let innermost = data
        .iter()
        .enumerate()
        .flat_map(|(id, snapshot)| snapshot.repo.paths.iter().map(move |path| (id, path)))
        .filter(|(_, path)| directory.starts_with(path))
        .max_by_key(|(_, path)| path.components().count());
    if let Some((id, _)) = innermost {
        return Some(id);
    }

    let common = git::common_dir(&directory).ok()?;
    data.iter()
        .position(|snapshot| snapshot.repo.common == common)
}

/// Resolves links in the part that still exists: a session's worktree may be gone.
fn resolve(path: &Path) -> PathBuf {
    for ancestor in path.ancestors() {
        if let Ok(real) = ancestor.canonicalize() {
            let rest = path.strip_prefix(ancestor).unwrap_or(Path::new(""));
            return if rest.as_os_str().is_empty() {
                real
            } else {
                real.join(rest)
            };
        }
    }
    path.to_owned()
}

#[cfg(test)]
mod tests;
