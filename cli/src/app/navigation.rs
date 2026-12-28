use std::time::Instant;

use crossterm::event::KeyCode;
use jiff::ToSpan;

use super::{App, Focus, METRICS, RECORDS, Record};
use crate::menu::{Page, Subset};

const TAB_COUNT: i32 = 4;

#[derive(Clone, Copy)]
enum Direction {
    Forward,
    Backward,
}

impl Direction {
    fn step(self) -> i32 {
        match self {
            Self::Forward => 1,
            Self::Backward => -1,
        }
    }

    fn advance(self, index: usize, last: usize) -> usize {
        index.saturating_add_signed(self.step() as isize).min(last)
    }
}

impl App {
    pub(super) fn story_key(&mut self, index: usize, code: KeyCode) {
        self.story = match code {
            KeyCode::Left | KeyCode::Backspace => Some(index.saturating_sub(1)),
            KeyCode::Right | KeyCode::Enter | KeyCode::Char(' ') => {
                let next = index + 1;
                (next < self.story_pages()).then_some(next)
            }
            KeyCode::Esc | KeyCode::Char('q') => None,
            _ => {
                return;
            }
        };
        self.reveal = Instant::now();
    }

    fn open_story(&mut self) {
        if self.report.rows.is_empty() {
            self.notice = Some(self.t("Нет коммитов для историй", "No commits for stories"));
            return;
        }

        self.story = Some(0);
        self.reveal = Instant::now();
    }

    pub(super) fn dashboard_key(&mut self, code: KeyCode) {
        match code {
            KeyCode::Char('q') => self.quit = true,
            KeyCode::Char('u') => self.show_updates(),
            KeyCode::Char('s') => self.open_settings(),
            KeyCode::Char('r') if !self.active() => self.refresh(),
            KeyCode::Char('?' | 'h') | KeyCode::F(1) => self.open(Page::Help),
            KeyCode::Char(' ') => self.open_story(),

            KeyCode::Char('p') => self.open(Page::Period),
            KeyCode::Char('[') => self.shift_period(Direction::Backward),
            KeyCode::Char(']') => self.shift_period(Direction::Forward),
            KeyCode::Char('i') => self.open(Page::Coverage),
            KeyCode::Char('a') => self.open(Page::Authors),
            KeyCode::Char('f' | '/') => self.open(Page::Scopes),
            KeyCode::Char('c') => self.open(Page::Commits(Subset::All)),

            KeyCode::Char(n @ '1'..='4') => self.switch_tab(n as usize - '1' as usize),
            KeyCode::Tab => self.cycle_focus(Direction::Forward),
            KeyCode::BackTab => self.cycle_focus(Direction::Backward),
            KeyCode::Esc => self.focus = Focus::Content,
            KeyCode::Enter => self.activate(),
            KeyCode::Left | KeyCode::Right | KeyCode::Up | KeyCode::Down => self.navigate(code),
            _ => {}
        }
    }

    fn open_settings(&mut self) {
        self.before = Some(self.settings.clone());
        self.open(Page::Settings);
    }

    fn shift_period(&mut self, direction: Direction) {
        self.filter.period = self.filter.period.shift(direction.step());
        self.recalculate(true);
    }

    fn cycle_focus(&mut self, direction: Direction) {
        use Focus::*;

        let dashboard = self.tab == 0 && !self.report.rows.is_empty();
        let order: &[Focus] = if dashboard {
            &[Content, Projects, Records, Period, Scope, Author, Page]
        } else {
            &[Content, Period, Scope, Author, Page]
        };

        let current = order
            .iter()
            .position(|&focus| focus == self.focus)
            .unwrap_or_default();
        let next = (current as i32 + direction.step()).rem_euclid(order.len() as i32);
        self.focus = order[next as usize];
    }

    pub(super) fn max_selection(&self) -> usize {
        match self.tab {
            1 => self.report.projects.len().saturating_sub(1),
            2 => METRICS.len() - 1,
            3 => self.report.events.len().saturating_sub(1),
            _ => 0,
        }
    }

    fn switch_tab(&mut self, tab: usize) {
        self.tab = tab;
        self.selected = 0;
        self.focus = Focus::Content;
    }

    fn move_tab(&mut self, direction: Direction) {
        let next = (self.tab as i32 + direction.step()).rem_euclid(TAB_COUNT);
        self.switch_tab(next as usize);
    }

    fn navigate(&mut self, code: KeyCode) {
        let direction = match code {
            KeyCode::Left | KeyCode::Up => Direction::Backward,
            KeyCode::Right | KeyCode::Down => Direction::Forward,
            _ => {
                return;
            }
        };
        let horizontal = matches!(code, KeyCode::Left | KeyCode::Right);

        match self.focus {
            Focus::Period => self.shift_period(direction),
            Focus::Page => {
                self.move_tab(direction);
                self.focus = Focus::Page;
            }
            Focus::Author | Focus::Scope => self.cycle_focus(direction),
            Focus::Projects | Focus::Records if horizontal => {
                self.focus = match direction {
                    Direction::Backward => Focus::Projects,
                    Direction::Forward => Focus::Records,
                };
            }
            Focus::Projects => {
                let last = self.report.projects.len().saturating_sub(1);
                self.dashboard_project = direction.advance(self.dashboard_project, last);
            }
            Focus::Records => {
                self.dashboard_record = direction.advance(self.dashboard_record, RECORDS.len() - 1);
            }
            Focus::Content => self.navigate_content(direction, horizontal),
        }
    }

    fn navigate_content(&mut self, direction: Direction, horizontal: bool) {
        match self.tab {
            0 => {
                let days = if horizontal { 7 } else { 1 };
                let delta = (direction.step() * days).days();
                if let Ok(day) = self.day.checked_add(delta) {
                    let bounds = self.bounds();
                    self.day = day.clamp(bounds.start, bounds.end);
                }
            }
            2 if self.columns > 1 => {
                let stride = if horizontal { 1 } else { self.columns };
                let delta = stride as isize * direction.step() as isize;
                if let Some(target) = self.selected.checked_add_signed(delta)
                    && target <= self.max_selection()
                {
                    self.selected = target;
                }
            }
            _ if horizontal => self.move_tab(direction),
            _ => self.selected = direction.advance(self.selected, self.max_selection()),
        }
    }

    pub fn activate(&mut self) {
        match self.focus {
            Focus::Period => self.open(Page::Period),
            Focus::Scope => self.open(Page::Scopes),
            Focus::Author => self.open(Page::Authors),
            Focus::Page => self.focus = Focus::Content,
            Focus::Projects => self.open_project(self.dashboard_project),
            Focus::Records => {
                let record = RECORDS[self.dashboard_record];
                if let Some(page) = self.record_page(record) {
                    self.open(page);
                }
            }
            Focus::Content => self.open_content(),
        }
    }

    fn open_content(&mut self) {
        if self.tab != 3 && self.report.rows.is_empty() {
            if self.data.is_empty() {
                self.open_settings();
            } else {
                self.open(Page::Period);
            }
            return;
        }

        match self.tab {
            0 => self.open(Page::Commits(Subset::Day(self.day))),
            1 => self.open_project(self.selected),
            2 => {
                let index = self.selected.min(METRICS.len() - 1);
                self.open(Page::Analysis(METRICS[index]));
            }
            _ if !self.report.events.is_empty() => self.open(Page::Event(self.selected)),
            _ => {}
        }
    }

    fn open_project(&mut self, index: usize) {
        if let Some(&(repo, _)) = self.report.projects.get(index) {
            self.open(Page::Project(repo));
        }
    }

    fn record_page(&self, record: Record) -> Option<Page> {
        let subset = match record {
            Record::Streak => Subset::Range(self.report.best_streak()?),
            Record::Day => {
                let (day, _) = self.report.peak_day()?;
                Subset::Day(day)
            }
            Record::Hour => Subset::Hour(self.report.peak_hour()?),
            Record::Commit => {
                let index = self.report.largest_commit()?;
                let (repo, commit) = self.report.rows[index];
                return Some(Page::Commit(repo, commit));
            }
        };

        Some(Page::Commits(subset))
    }
}
