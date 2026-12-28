use std::collections::BTreeMap;
use std::num::NonZeroUsize;
use std::path::{Path, PathBuf};
use std::sync::Arc;

use jiff::civil::Date;
use serde::{Deserialize, Serialize};

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct Repo {
    pub common: PathBuf,
    pub paths: Vec<PathBuf>,
    pub emails: Vec<String>,
}

impl Repo {
    /// The folder name of the first checkout.
    pub fn name(&self) -> String {
        let name = self.paths.first().and_then(|path| path.file_name());

        name.map(|name| name.to_string_lossy().into_owned())
            .unwrap_or_else(|| "—".into())
    }
}

#[derive(Clone, Debug, Default, Serialize, Deserialize)]
pub struct Snapshot {
    pub repo: Repo,
    pub signature: String,

    // The UI can keep reading the current history while the worker checks refs.
    pub commits: Arc<Vec<Commit>>,
    pub events: Vec<Event>,
    pub reflog_range: Option<(i64, i64)>,
    pub partial: bool,
}

#[derive(Clone, Debug, Default, Serialize, Deserialize)]
pub struct Commit {
    pub oid: String,
    pub email: String,
    pub time: i64,
    pub merge: bool,
    pub files: Vec<Change>,
}

#[derive(Clone, Debug, Default, Serialize, Deserialize)]
pub struct Change {
    pub path: String,
    pub added: u64,
    pub deleted: u64,
    pub binary: bool,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Event {
    pub time: i64,
    pub email: String,
    pub kind: Action,
    pub worktree: PathBuf,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum Action {
    Checkout,
    Rebase,
    Reset,
}

#[derive(Clone, Debug, Default, Serialize, Deserialize)]
pub struct Settings {
    pub roots: Vec<PathBuf>,
    pub excluded: Vec<PathBuf>,
    pub profiles: Vec<Profile>,

    pub english: bool,
    pub all_files: bool,
    pub reduced_motion: bool,
    #[serde(default)]
    pub limita_disabled: bool,
    #[serde(default)]
    pub theme: Theme,
    #[serde(default)]
    pub palette: Palette,
    #[serde(default)]
    pub diff_line_limit: Option<NonZeroUsize>,
    #[serde(default)]
    pub updates: crate::updates::Preferences,
}

pub const DEFAULT_DIFF_LIMIT: usize = 5_000;

impl Settings {
    pub fn diff_limit(&self) -> usize {
        self.diff_line_limit
            .map_or(DEFAULT_DIFF_LIMIT, NonZeroUsize::get)
    }

    pub fn excludes(&self, path: &Path) -> bool {
        self.excluded.iter().any(|prefix| path.starts_with(prefix))
    }

    pub fn has_author_emails(&self) -> bool {
        self.profiles
            .iter()
            .any(|profile| !profile.emails.is_empty())
    }
}

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct Profile {
    pub name: String,
    pub emails: Vec<String>,
    pub fingerprints: Vec<String>,
}

#[derive(Clone, Debug)]
pub struct Filter {
    pub period: Period,
    pub scope: Scope,
    pub emails: Option<Vec<String>>,
    pub all_files: bool,
}

#[derive(Clone, Default, Debug, PartialEq)]
pub enum Scope {
    #[default]
    All,
    Folder(PathBuf),
    Repo(PathBuf), // common directory
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Period {
    Day(Date),
    Week(Date),
    Month(Date),
    Quarter(Date),
    Year(Date),
    All,
    Custom(Span),
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Span {
    pub start: Date,
    pub end: Date, // inclusive
}

#[derive(Debug, Default)]
pub struct Report {
    pub rows: Vec<(usize, usize)>, // snapshot and commit indices, newest first, non-merges
    pub events: Vec<(usize, usize)>, // snapshot and event indices, newest first
    pub merges: usize,

    pub days: BTreeMap<Date, usize>,
    pub hours: [usize; 24],
    pub weekdays: [usize; 7],
    pub streak: usize,
    pub streak_start: Option<Date>,
    pub previous: Option<usize>, // previous period count

    pub added: u64,
    pub deleted: u64,
    pub median: f64,
    pub sizes: Vec<u64>, // aligned with rows

    pub projects: Vec<(usize, usize)>, // snapshot index, count descending
    pub files: Vec<(usize, String, usize)>, // snapshot index, path, count descending
    pub languages: Vec<(String, u64)>, // descending by changed lines
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Serialize, Deserialize)]
pub enum Theme {
    #[default]
    Auto,
    Light,
    Dark,
    Mono,
}

impl Theme {
    pub fn next_mode(self) -> Self {
        match self {
            Self::Auto => Self::Light,
            Self::Light => Self::Dark,
            Self::Dark => Self::Mono,
            Self::Mono => Self::Auto,
        }
    }
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub enum Palette {
    #[default]
    Ocean,
    Mint,
    Amber,
    Violet,
}

impl Palette {
    pub const ALL: [Self; 4] = [Self::Ocean, Self::Mint, Self::Amber, Self::Violet];

    pub fn name(self) -> &'static str {
        match self {
            Self::Ocean => "Ocean",
            Self::Mint => "Mint",
            Self::Amber => "Amber",
            Self::Violet => "Violet",
        }
    }
}
