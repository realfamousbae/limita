pub mod choices;
mod details;
mod input;
mod settings;
mod setup;

use std::path::PathBuf;

use crossterm::event::KeyCode;
use jiff::civil::Date;

use crate::app::{App, Author, Focus, Metric, shortcut};
use crate::model::*;
use crate::viewer::Viewer;

#[derive(Clone)]
pub enum Page {
    Roots,
    Review,
    Profiles,
    Profile(usize),
    Keys(usize),
    Settings,
    Palette,
    Confirm(bool),
    Period,
    Scopes,
    Authors,
    Help,
    Coverage,
    Analysis(Metric),
    Commits(Subset),
    Commit(usize, usize),
    Project(usize),
    Event(usize),
}

#[derive(Clone)]
pub enum Subset {
    All,
    Project(usize),
    Day(Date),
    Range(Span),
    File(usize, String),
    Language(String),
    Hour(usize),
    Weekday(usize),
}

#[derive(Clone, Copy)]
pub enum Edit {
    Root,
    Exclude,
    Profile,
    Name(usize),
    Email(usize),
    Range,
    DiffLimit,
}

const PAGE_STEP: usize = 10;

#[derive(Clone)]
enum Cmd {
    Go(Page),
    Back,
    Info,
    Diff(usize, usize, Option<usize>),

    Preview,
    Suggest,
    Apply,
    Edit(Edit),
    Change(Setting),
    RemoveProfile(usize),
    ChoosePalette(Palette),
    ShowUpdates,
    ClearCache,
    EraseData,

    Period(Period),
    Scope(Scope),
    Author(Author),
}

#[derive(Clone)]
enum Setting {
    RemoveRoot(usize),
    Exclusion(PathBuf),
    Email(usize, String),
    Key(usize, String),
    Language,
    AutomaticUpdates,
    Motion,
    Limita,
    Files,
    Theme,
}

pub struct Dialog {
    pub page: Page,
    pub title: String,
    pub hint: String,
    pub selected: usize,
    pub query: Option<String>,
    items: Vec<(String, Cmd)>,
}

impl Dialog {
    fn new(page: Page) -> Self {
        Self {
            page,
            title: String::new(),
            hint: String::new(),
            selected: 0,
            query: None,
            items: Vec::new(),
        }
    }

    fn add(&mut self, text: impl Into<String>, cmd: Cmd) {
        self.items.push((text.into(), cmd));
    }

    pub fn lines(&self) -> impl Iterator<Item = &str> {
        self.filtered().map(|(label, _)| label.as_str())
    }

    fn filtered(&self) -> impl Iterator<Item = &(String, Cmd)> {
        let query = self.query.as_deref().unwrap_or_default().to_lowercase();
        self.items
            .iter()
            .filter(move |(line, _)| query.is_empty() || line.to_lowercase().contains(&query))
    }

    fn selected_command(&self) -> Option<&Cmd> {
        self.filtered().nth(self.selected).map(|(_, cmd)| cmd)
    }

    fn full_diff(&self) -> Option<Cmd> {
        if let Page::Commit(repo, commit) = self.page {
            return Some(Cmd::Diff(repo, commit, None));
        }

        let Cmd::Go(Page::Commit(repo, commit)) = self.selected_command()? else {
            return None;
        };

        Some(Cmd::Diff(*repo, *commit, None))
    }

    fn edit_search(&mut self, code: KeyCode) -> bool {
        let Some(query) = self.query.as_mut() else {
            return false;
        };

        match code {
            KeyCode::Char(c) if !c.is_control() => query.push(c),
            KeyCode::Backspace => {
                query.pop();
            }
            KeyCode::Esc => self.query = None,
            _ => {
                return false;
            }
        }

        self.selected = 0;
        true
    }

    fn command_for_key(&mut self, code: KeyCode) -> Option<Cmd> {
        // A printable character in the search field is never a shortcut.
        if self.edit_search(code) {
            return None;
        }

        match shortcut(code) {
            KeyCode::Esc => Some(Cmd::Back),
            KeyCode::Enter | KeyCode::Char(' ') => self.selected_command().cloned(),
            KeyCode::Char('d') => self.full_diff(),
            KeyCode::Char('l') if matches!(self.page, Page::Roots | Page::Settings) => {
                Some(Cmd::Change(Setting::Language))
            }
            KeyCode::Char('/') if !matches!(self.page, Page::Palette) => {
                self.query = Some(String::new());
                None
            }
            navigation => {
                self.move_selection(navigation);
                None
            }
        }
    }

    fn move_selection(&mut self, code: KeyCode) {
        let last = self.lines().count().saturating_sub(1);
        self.selected = match code {
            KeyCode::Up | KeyCode::BackTab => self.selected.checked_sub(1).unwrap_or(last),
            KeyCode::Down | KeyCode::Tab if self.selected >= last => 0,
            KeyCode::Down | KeyCode::Tab => self.selected + 1,
            KeyCode::PageUp => self.selected.saturating_sub(PAGE_STEP),
            KeyCode::PageDown => (self.selected + PAGE_STEP).min(last),
            KeyCode::Home => 0,
            KeyCode::End => last,
            _ => self.selected,
        };
    }
}

impl App {
    pub fn visible_palette(&self) -> Palette {
        if let Some(menu) = self.menus.last()
            && matches!(menu.page, Page::Palette)
            && let Some((_, Cmd::ChoosePalette(palette))) = menu.items.get(menu.selected)
        {
            return *palette;
        }

        self.settings.palette
    }

    fn repo_path(&self, repo: usize) -> Option<&std::path::Path> {
        let paths = &self.data[repo].repo.paths;
        let path = match &self.filter.scope {
            Scope::Folder(folder) => paths.iter().find(|path| path.starts_with(folder)),
            _ => paths.first(),
        };

        path.map(PathBuf::as_path)
    }

    fn open_diff(&mut self, repo: usize, commit: usize, file: Option<usize>) {
        let revision = &self.data[repo].commits[commit];
        let path = file.map(|index| revision.files[index].path.clone());
        let viewer = Viewer::open(
            self.project(repo),
            revision.oid.clone(),
            path,
            self.repo_path(repo),
            self.settings.diff_limit(),
        );

        self.viewer = Some(viewer);
    }

    pub fn open(&mut self, page: Page) {
        let menu = self.dialog(page);
        self.menus.push(menu);
    }

    fn reload(&mut self) {
        let Some(old) = self.menus.pop() else {
            return;
        };

        let mut menu = self.dialog(old.page);
        menu.query = old.query;
        let last = menu.lines().count().saturating_sub(1);
        menu.selected = old.selected.min(last);

        self.menus.push(menu);
    }

    fn back(&mut self) {
        let dismissed = self.menus.pop();
        if !self.menus.is_empty() {
            self.reload();
            return;
        }

        if let Some(saved) = self.before.take() {
            self.settings = saved;
        } else if matches!(dismissed.map(|dialog| dialog.page), Some(Page::Roots)) {
            self.quit = true;
        }
    }

    pub fn menu_key(&mut self, code: KeyCode) {
        if self.input.is_some() {
            self.edit_key(code);
            return;
        }

        let Some(menu) = self.menus.last_mut() else {
            return;
        };

        if let Some(command) = menu.command_for_key(code) {
            self.command(command);
        }
    }

    fn command(&mut self, command: Cmd) {
        match command {
            Cmd::Go(page) => self.open(page),
            Cmd::Back => self.back(),
            Cmd::Info => {}
            Cmd::Diff(repo, commit, file) => self.open_diff(repo, commit, file),

            Cmd::Preview => self.start_preview(),
            Cmd::Suggest => self.review_profiles(),
            Cmd::Apply => self.apply_settings(),
            Cmd::Edit(field) => self.begin_edit(field),
            Cmd::Change(setting) => self.change_setting(setting),
            Cmd::RemoveProfile(index) => {
                self.settings.profiles.remove(index);
                self.back();
            }
            Cmd::ChoosePalette(palette) => {
                self.settings.palette = palette;
                self.back();
            }
            Cmd::ShowUpdates => self.check_updates_now(),
            Cmd::ClearCache => self.clear_cache(),
            Cmd::EraseData => self.erase_data(),

            Cmd::Period(period) => {
                self.filter.period = period;
                self.apply_filter();
            }
            Cmd::Scope(scope) => {
                self.filter.scope = scope;
                self.apply_filter();
            }
            Cmd::Author(author) => {
                self.author = author;
                self.apply_filter();
            }
        }
    }

    fn apply_filter(&mut self) {
        self.menus.clear();
        self.focus = Focus::Content;
        self.recalculate(true);
    }
}
