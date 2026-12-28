mod navigation;
mod scan;

use std::path::PathBuf;
use std::sync::mpsc::Receiver;
use std::time::{Duration, Instant};

use crossterm::event::{KeyCode, KeyEvent, KeyModifiers};
use jiff::civil::{Date, DateTime};
use jiff::tz::TimeZone;
use jiff::{Timestamp, Zoned};

use crate::menu::{Dialog, Edit, Page};
use crate::model::*;
use crate::tokens::{Activity, Tokens, Usage};
use crate::{stats, vault, vault::Vault, viewer::Viewer};

const INITIAL_VIEWPORT: (u16, u16) = (80, 24);
const MIN_VIEWER_WIDTH: u16 = 40;
const STORY_REVEAL: Duration = Duration::from_millis(300);

#[derive(Clone, Debug, Default, PartialEq)]
pub enum Author {
    #[default]
    Mine,
    Profile(usize),
    All,
    Email(String),
}

impl Author {
    pub fn from_settings(settings: &Settings) -> Self {
        if settings.has_author_emails() {
            Self::Mine
        } else {
            Self::All
        }
    }

    pub fn emails(&self, profiles: &[Profile]) -> Option<Vec<String>> {
        match self {
            Self::All => None,
            Self::Email(email) => Some(vec![email.clone()]),
            Self::Mine => {
                let addresses = profiles.iter().flat_map(|profile| &profile.emails);
                Some(addresses.cloned().collect())
            }
            Self::Profile(index) => {
                // A missing profile must never widen the filter to every author.
                let profile = profiles.get(*index);
                Some(profile.map(|p| p.emails.clone()).unwrap_or_default())
            }
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Focus {
    Page,
    Period,
    Scope,
    Author,
    Content,
    Projects,
    Records,
}

#[derive(Clone, Copy)]
pub enum Record {
    Streak,
    Day,
    Hour,
    Commit,
}

pub const RECORDS: [Record; 4] = [Record::Streak, Record::Day, Record::Hour, Record::Commit];

#[derive(Clone, Copy, PartialEq)]
pub enum Metric {
    Languages,
    Files,
    Sizes,
    Hours,
    Weekdays,
    PeakDays,
}

pub const METRICS: [Metric; 6] = [
    Metric::Languages,
    Metric::Files,
    Metric::Sizes,
    Metric::Hours,
    Metric::Weekdays,
    Metric::PeakDays,
];

const GIT_STORIES: usize = 6;

pub fn analysis_columns(width: u16) -> usize {
    match width {
        0..80 => 1,
        80..140 => 2,
        _ => 3,
    }
}

#[derive(Default)]
pub struct Progress {
    pub done: usize,
    pub total: usize,
    pub unreadable: usize,
    pub failed: Vec<PathBuf>,
}

#[derive(Default)]
struct SavedState {
    vault: Option<Vault>,
    settings: Option<Settings>,
    snapshots: Vec<Snapshot>,
}

impl SavedState {
    fn load() -> Result<Self, ()> {
        let vault = Vault::open()?;
        let (settings, snapshots) = (vault.settings(), vault.load());

        Ok(Self {
            vault: Some(vault),
            settings: settings?,
            snapshots: snapshots?,
        })
    }
}

pub struct App {
    pub settings: Settings,
    pub before: Option<Settings>,
    pub vault: Option<Vault>,

    pub data: Vec<Snapshot>,
    pub filter: Filter,
    pub author: Author,
    pub report: Report,
    pub tokens: Option<Tokens>, // none in a memory-only session

    pub progress: Progress,
    pub preview: Vec<Repo>,
    pub discovery_errors: usize,
    worker: Option<Receiver<scan::Message>>,
    discovery: Option<Receiver<(Vec<Repo>, usize)>>,

    pub tab: usize,
    pub focus: Focus,
    pub selected: usize,
    pub dashboard_project: usize,
    pub dashboard_record: usize,
    pub day: Date,
    pub columns: usize,
    pub viewport: (u16, u16),

    pub menus: Vec<Dialog>,
    pub input: Option<(Edit, String)>,
    pub story: Option<usize>,
    pub reveal: Instant,
    pub viewer: Option<Viewer>,

    pub quit: bool,
    pub notice: Option<&'static str>,
}

impl App {
    #[cfg(test)]
    pub(crate) fn isolated() -> Self {
        let memory_only = true;
        Self::new(memory_only)
    }

    pub fn new(memory: bool) -> Self {
        let saved = if memory {
            SavedState::default()
        } else {
            SavedState::load().unwrap_or_default()
        };
        let first_run = saved.settings.is_none();
        let today = Zoned::now().date();

        let mut app = Self {
            settings: saved.settings.unwrap_or_else(defaults),
            before: None,
            vault: saved.vault,

            data: saved.snapshots,
            filter: Filter {
                period: Period::Year(today),
                scope: Scope::All,
                emails: Some(Vec::new()),
                all_files: false,
            },
            author: Author::Mine,
            report: Report::default(),
            tokens: (!memory).then(Tokens::default),

            progress: Progress::default(),
            preview: Vec::new(),
            discovery_errors: 0,
            worker: None,
            discovery: None,

            tab: 0,
            focus: Focus::Content,
            selected: 0,
            dashboard_project: 0,
            dashboard_record: 0,
            day: today,
            columns: 1,
            viewport: INITIAL_VIEWPORT,

            menus: Vec::new(),
            input: None,
            story: None,
            reveal: Instant::now(),
            viewer: None,

            quit: false,
            notice: None,
        };

        app.restrict_cache();
        if first_run {
            app.open(Page::Roots);
        } else {
            app.author = Author::from_settings(&app.settings);
            app.recalculate(true);
            app.refresh();
        }

        if !memory && app.vault.is_none() {
            app.notice = Some(if vault::blocked_by_old_version() {
                app.t(
                    "Закройте lcommit-recap и откройте limita снова: настройки ещё не перенесены.",
                    "Quit lcommit-recap and reopen limita: your settings have not moved yet.",
                )
            } else {
                app.t(
                    "Хранилище недоступно. Работа только в памяти.",
                    "Storage unavailable. Memory only.",
                )
            });
        }

        app
    }

    pub fn t(&self, ru: &'static str, en: &'static str) -> &'static str {
        if self.settings.english { en } else { ru }
    }

    pub fn project(&self, index: usize) -> String {
        self.data[index].repo.name()
    }

    pub fn refresh_tokens(&mut self) {
        if let Some(tokens) = &mut self.tokens {
            if self.settings.tokens_disabled {
                tokens.clear();
            } else {
                tokens.refresh();
            }
        }
    }

    /// The token history covers everything the user did on this computer. It cannot be
    /// narrowed down to a project or an author, so a narrower filter hides it.
    pub fn ai_usage(&self) -> Option<Usage> {
        let everything =
            self.filter.scope == Scope::All && self.author == Author::from_settings(&self.settings);
        let activity = self.activity().filter(|_| everything)?;
        activity.usage(self.filter.period.span())
    }

    fn activity(&self) -> Option<&Activity> {
        self.tokens.as_ref()?.activity.as_ref()
    }

    pub fn story_pages(&self) -> usize {
        GIT_STORIES + usize::from(self.ai_usage().is_some())
    }

    pub fn animating(&self) -> bool {
        self.story.is_some()
            && !self.settings.reduced_motion
            && self.reveal.elapsed() < STORY_REVEAL
    }

    pub fn recalculate(&mut self, reset_selection: bool) {
        self.filter.all_files = self.settings.all_files;
        self.filter.emails = self.author.emails(&self.settings.profiles);
        self.report = stats::report(&self.data, &self.filter);

        if reset_selection {
            self.day = self.initial_day();
            self.selected = 0;
            self.dashboard_project = 0;
            self.dashboard_record = 0;
        }

        let last_project = self.report.projects.len().saturating_sub(1);
        self.dashboard_project = self.dashboard_project.min(last_project);
        self.selected = self.selected.min(self.max_selection());

        let dashboard_focus = matches!(self.focus, Focus::Projects | Focus::Records);
        if self.report.rows.is_empty() && dashboard_focus {
            self.focus = Focus::Content;
        }
    }

    fn initial_day(&self) -> Date {
        if let Some(&last) = self.report.days.keys().next_back() {
            return last;
        }

        self.filter
            .period
            .span()
            .map_or_else(|| Zoned::now().date(), |span| span.start)
    }

    pub fn bounds(&self) -> Span {
        let today = Zoned::now().date();
        if let Some(span) = self.filter.period.span() {
            return span;
        }

        let days = &self.report.days;
        Span {
            start: days.keys().next().copied().unwrap_or(today),
            end: days.keys().next_back().copied().unwrap_or(today),
        }
    }

    pub fn persist(&mut self, action: impl FnOnce(&mut Vault) -> Result<(), ()>) {
        if let Some(vault) = self.vault.as_mut()
            && action(vault).is_err()
        {
            self.vault = None;
            self.notice = Some(self.t(
                "Сохранить не удалось. Только в памяти.",
                "Save failed. Memory only.",
            ));
        }
    }

    pub fn resize(&mut self, width: u16, height: u16) {
        if self.viewport.0 != width
            && width >= MIN_VIEWER_WIDTH
            && let Some(viewer) = &mut self.viewer
        {
            viewer.focus_hit(width);
        }

        self.viewport = (width, height);
        self.columns = analysis_columns(width);
    }

    pub fn update(&mut self) -> bool {
        let tokens_changed = self.tokens.as_mut().is_some_and(Tokens::update);
        let workspace_changed = self.update_workspace();
        tokens_changed || workspace_changed
    }

    pub fn key(&mut self, key: KeyEvent) {
        if is_interrupt(key) {
            self.viewer = None;
            self.quit = true;
            return;
        }

        self.notice = None;
        if let Some(viewer) = &mut self.viewer {
            if viewer.key(key, self.viewport) {
                self.viewer = None;
            }
            return;
        }

        if self.searching() {
            if key.code == KeyCode::Esc {
                self.discovery = None;
            }
            return;
        }

        if self.input.is_some() || !self.menus.is_empty() {
            self.menu_key(key.code);
            return;
        }

        let code = shortcut(key.code);
        if let Some(index) = self.story {
            self.story_key(index, code);
        } else {
            self.dashboard_key(code);
        }
    }
}

pub fn date(time: i64) -> DateTime {
    let instant = Timestamp::from_second(time).unwrap_or_default();
    TimeZone::system().to_datetime(instant)
}

pub fn is_interrupt(key: KeyEvent) -> bool {
    key.modifiers.contains(KeyModifiers::CONTROL) && matches!(key.code, KeyCode::Char('c' | 'с'))
}

pub fn shortcut(code: KeyCode) -> KeyCode {
    let KeyCode::Char(c) = code else {
        return code;
    };

    let letter = c.to_lowercase().next().unwrap_or(c);
    let translated = "йцукенгшщзхъфывапролджэячсмитьбю"
        .chars()
        .zip("qwertyuiop[]asdfghjkl;'zxcvbnm,.".chars())
        .find_map(|(ru, en)| (ru == letter).then_some(en))
        .unwrap_or(letter);

    KeyCode::Char(translated)
}

fn defaults() -> Settings {
    let roots = dirs::home_dir()
        .into_iter()
        .map(|home| home.join("Projects"))
        .filter_map(|root| root.canonicalize().ok())
        .filter(|root| root.is_dir())
        .collect();

    Settings {
        roots,
        ..Settings::default()
    }
}
