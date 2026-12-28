//! One transient session. Source line indices survive reflow and streaming.
use std::path::Path;
use std::time::{Duration, Instant};

use crossterm::event::{KeyCode, KeyEvent, KeyModifiers};
use unicode_width::UnicodeWidthStr;

use crate::app::shortcut;
use crate::git::patch::{Failure, Stream, Update};
use crate::patch::{Kind, Patch, Row};

const TWO_COLUMNS: u16 = 110;
const MIN_SPLIT: u16 = 80;
const SCROLL_COLUMNS: usize = 6;
const VIEW_CHROME_ROWS: u16 = 6;
const MATCH_PADDING: usize = 4;
const MATCH_GUTTER: u16 = 20;
const QUERY_BYTE_LIMIT: usize = 4096;
const WORK_PER_FRAME: Duration = Duration::from_millis(6);

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Status {
    Loading,
    Paused,
    Done,
    Failed(Failure),
    Cancelled,
}

#[derive(Clone, Copy, Default, PartialEq)]
enum Mode {
    #[default]
    Auto,
    Unified,
    Split,
}

impl Mode {
    fn cycle(self, width: u16) -> Self {
        // Start with the opposite of the automatic layout at the current width.
        match (self, width >= TWO_COLUMNS) {
            (Self::Auto, true) | (Self::Split, false) => Self::Unified,
            (Self::Auto, false) | (Self::Unified, true) => Self::Split,
            _ => Self::Auto,
        }
    }
}

pub struct Viewer {
    pub repo: String,
    pub oid: String,
    pub file: Option<String>,
    pub patch: Patch,

    pub cursor: usize,
    pub horizontal: usize,
    widest: usize,
    mode: Mode,

    pub status: Status,
    pub confirm: Option<bool>,
    pub resumed: bool,
    stream: Option<Stream>,

    pub query: String,
    pub searching: bool,
    search_origin: usize,
    occurrence: usize,
    // Cumulative hits per source line bound the index even for a common
    // one-character query in a large minified file.
    match_ends: Vec<usize>,
}

impl Viewer {
    pub fn open(
        repo: String,
        oid: String,
        file: Option<String>,
        root: Option<&Path>,
        limit: usize,
    ) -> Self {
        let opened = match root {
            Some(path) => Stream::start(path, &oid, file.as_deref(), limit),
            None => Err(Failure::Missing),
        };
        let (stream, status) = match opened {
            Ok(stream) => (Some(stream), Status::Loading),
            Err(error) => (None, Status::Failed(error)),
        };

        Self {
            repo,
            oid,
            file,
            patch: Patch::default(),

            cursor: 0,
            horizontal: 0,
            widest: 0,
            mode: Mode::Auto,

            stream,
            status,
            confirm: None,
            resumed: false,

            query: String::new(),
            searching: false,
            search_origin: 0,
            occurrence: 0,
            match_ends: Vec::new(),
        }
    }

    pub fn loading(&self) -> bool {
        self.status == Status::Loading
    }

    pub fn auto(&self) -> bool {
        self.mode == Mode::Auto
    }

    pub fn split(&self, width: u16) -> bool {
        match self.mode {
            Mode::Auto => width >= TWO_COLUMNS,
            Mode::Split => width >= MIN_SPLIT,
            Mode::Unified => false,
        }
    }

    pub fn top(&self, width: u16, height: u16) -> usize {
        if self.patch.lines.is_empty() {
            return 0;
        }

        let split = self.split(width);
        let row = self.patch.row_for_line(split, self.cursor);
        let visible = height.saturating_sub(VIEW_CHROME_ROWS) as usize;
        let last_start = self.patch.row_count(split).saturating_sub(visible);
        row.saturating_sub(visible / 2).min(last_start)
    }

    pub fn update(&mut self) -> bool {
        if !self.loading() {
            return false;
        }

        let started = Instant::now();
        let mut changed = false;
        while started.elapsed() < WORK_PER_FRAME {
            let Some(message) = self.stream.as_ref().and_then(Stream::poll) else {
                break;
            };

            changed = true;
            match message {
                Update::Lines(lines) => self.append(lines),
                Update::Paused => self.status = Status::Paused,
                Update::Done => self.stop(Status::Done),
                Update::Failed(failure) => self.stop(Status::Failed(failure)),
            }
            if !self.loading() {
                break;
            }
        }

        changed
    }

    fn append(&mut self, lines: Vec<String>) {
        for text in &lines {
            self.widest = self.widest.max(text.width());
            if !self.query.is_empty() {
                let new_hits = text.matches(&self.query).count();
                self.match_ends.push(self.match_count() + new_hits);
            }
        }
        self.patch.append(lines);
    }

    fn stop(&mut self, status: Status) {
        self.status = status;
        self.stream = None;
    }

    // True closes the session; the underlying commit dialog stays untouched.
    pub fn key(&mut self, key: KeyEvent, (width, height): (u16, u16)) -> bool {
        if let Some(load_all) = self.confirm {
            self.confirm_key(key.code, load_all);
            return false;
        }
        if self.searching {
            self.search_key(key.code, width);
            return false;
        }

        let code = shortcut(key.code);
        match code {
            KeyCode::Esc if self.resumed && self.loading() => self.stop(Status::Cancelled),
            KeyCode::Esc | KeyCode::Char('q') => {
                return true;
            }
            KeyCode::Char('l') if self.status == Status::Paused => self.confirm = Some(false),
            KeyCode::Char('v') => {
                self.mode = self.mode.cycle(width);
                self.focus_hit(width);
            }
            KeyCode::Char('/') => self.begin_search(),
            KeyCode::Char('n') => {
                let backwards = key.modifiers.contains(KeyModifiers::SHIFT)
                    || matches!(key.code, KeyCode::Char(c) if c.is_uppercase());
                self.next_match(backwards, width);
            }
            _ => self.navigate(code, width, height),
        }
        false
    }

    fn confirm_key(&mut self, code: KeyCode, load_all: bool) {
        match code {
            KeyCode::Left => self.confirm = Some(false),
            KeyCode::Right => self.confirm = Some(true),
            KeyCode::Tab | KeyCode::BackTab => self.confirm = Some(!load_all),
            KeyCode::Esc => self.confirm = None,
            KeyCode::Enter => {
                self.confirm = None;
                if load_all && let Some(stream) = &self.stream {
                    self.resumed = true;
                    self.status = Status::Loading;
                    stream.resume();
                }
            }
            _ => {}
        }
    }

    fn navigate(&mut self, code: KeyCode, width: u16, height: u16) {
        let split = self.split(width);
        let page = height.saturating_sub(VIEW_CHROME_ROWS).max(1) as isize;

        match code {
            KeyCode::Up => self.scroll(-1, split),
            KeyCode::Down => self.scroll(1, split),
            KeyCode::PageUp => self.scroll(-page, split),
            KeyCode::PageDown => self.scroll(page, split),
            KeyCode::Home => self.jump(0),
            KeyCode::End => {
                self.scroll(isize::MAX, split);
                self.horizontal = 0;
            }
            KeyCode::Left => self.horizontal = self.horizontal.saturating_sub(SCROLL_COLUMNS),
            KeyCode::Right => {
                self.horizontal =
                    (self.horizontal + SCROLL_COLUMNS).min(self.widest.saturating_sub(1))
            }
            KeyCode::Char('[') => self.change_file(-1),
            KeyCode::Char(']') => self.change_file(1),
            _ => {}
        }
    }

    fn scroll(&mut self, delta: isize, split: bool) {
        if self.patch.lines.is_empty() {
            return;
        }

        let row = self.patch.row_for_line(split, self.cursor);
        let next = row
            .saturating_add_signed(delta)
            .min(self.patch.row_count(split) - 1);
        if next == row {
            return;
        }

        self.cursor = match self.patch.row(split, next) {
            Row::Full(index) => index,
            Row::Pair(left, right) => left.or(right).unwrap_or(self.cursor),
        };
        self.occurrence = 0;
    }

    fn jump(&mut self, source: usize) {
        self.cursor = source;
        self.horizontal = 0;
        self.occurrence = 0;
    }

    fn change_file(&mut self, direction: isize) {
        let Some(current) = self.patch.file_at(self.cursor) else {
            return;
        };
        let next = current.saturating_add_signed(direction);
        if let Some(&target) = self.patch.files.get(next) {
            self.jump(target);
        }
    }

    fn begin_search(&mut self) {
        self.searching = true;
        self.search_origin = self.cursor;
        self.query.clear();
        self.match_ends.clear();
        self.occurrence = 0;
    }

    fn search_key(&mut self, code: KeyCode, width: u16) {
        match code {
            KeyCode::Esc => {
                self.searching = false;
                self.query.clear();
                self.match_ends.clear();
                self.jump(self.search_origin);
                return;
            }
            KeyCode::Enter => {
                self.searching = false;
                return;
            }
            KeyCode::Backspace => {
                self.query.pop();
            }
            KeyCode::Char(c) if !c.is_control() && self.query.len() < QUERY_BYTE_LIMIT => {
                self.query.push(c)
            }
            _ => {
                return;
            }
        }

        self.match_ends.clear();
        self.occurrence = 0;
        if self.query.is_empty() {
            self.jump(self.search_origin);
            return;
        }

        let mut count = 0;
        for line in &self.patch.lines {
            count += line.text.matches(&self.query).count();
            self.match_ends.push(count);
        }

        let first = self.before_line(self.search_origin);
        self.reveal_match(first, width);
    }

    fn before_line(&self, source: usize) -> usize {
        source
            .checked_sub(1)
            .map_or(0, |previous| self.match_ends[previous])
    }

    pub fn match_count(&self) -> usize {
        self.match_ends.last().copied().unwrap_or(0)
    }

    pub fn current_match(&self) -> Option<usize> {
        let end = *self.match_ends.get(self.cursor)?;
        let index = self.before_line(self.cursor) + self.occurrence;
        (index < end).then_some(index)
    }

    pub fn match_offset(&self, source: usize) -> Option<usize> {
        if self.query.is_empty() {
            return None;
        }

        let occurrence = if self.cursor == source {
            self.occurrence
        } else {
            0
        };
        let text = &self.patch.lines[source].text;
        text.match_indices(&self.query)
            .nth(occurrence)
            .map(|(offset, _)| offset)
    }

    fn next_match(&mut self, backwards: bool, width: u16) {
        let count = self.match_count();
        if count == 0 {
            return;
        }

        let start = self.before_line(self.cursor) + self.occurrence;
        let next = if backwards {
            start.checked_sub(1).unwrap_or(count - 1)
        } else {
            start + usize::from(self.current_match().is_some())
        };
        self.reveal_match(next, width);
    }

    fn reveal_match(&mut self, index: usize, width: u16) {
        let count = self.match_count();
        if count == 0 {
            return;
        }

        let index = index % count;
        let source = self.match_ends.partition_point(|&end| end <= index);
        self.jump(source);
        self.occurrence = index - self.before_line(source);
        self.focus_hit(width);
    }

    pub fn focus_hit(&mut self, width: u16) {
        if self.current_match().is_none() {
            return;
        }
        let Some(offset) = self.match_offset(self.cursor) else {
            return;
        };

        let line = &self.patch.lines[self.cursor];
        let prefixed = matches!(line.kind, Kind::Add | Kind::Remove | Kind::Context);
        let column = line.text[..offset]
            .width()
            .saturating_sub(usize::from(prefixed));

        let pane = if self.split(width) { width / 2 } else { width };
        let end = self.horizontal + pane.saturating_sub(MATCH_GUTTER) as usize;
        if column < self.horizontal || column + self.query.width() > end {
            self.horizontal = column.saturating_sub(MATCH_PADDING);
        }
    }
}
