mod calendar;
mod files;
#[cfg(test)]
mod tests;

pub use files::language;

use std::cmp::Reverse;
use std::collections::{HashMap, HashSet};

use jiff::civil::{Date, DateTime};
use jiff::tz::TimeZone;
use jiff::{Timestamp, ToSpan, Zoned};

use self::calendar::ReportWindow;
use crate::model::{Filter, Repo, Report, Scope, Snapshot, Span};

pub fn matches_scope(repo: &Repo, scope: &Scope) -> bool {
    match scope {
        Scope::All => true,
        Scope::Repo(common) => repo.common == *common,
        Scope::Folder(folder) => repo.paths.iter().any(|path| path.starts_with(folder)),
    }
}

pub fn matches_author(email: &str, filter: &Filter) -> bool {
    let Some(addresses) = &filter.emails else {
        return true;
    };

    let email = email.trim();
    addresses
        .iter()
        .any(|candidate| candidate.trim().eq_ignore_ascii_case(email))
}

pub fn include_file(path: &str, all_files: bool) -> bool {
    all_files || !files::excluded(path)
}

pub fn report(data: &[Snapshot], filter: &Filter) -> Report {
    report_at(data, filter, &Zoned::now())
}

fn report_at(data: &[Snapshot], filter: &Filter, clock: &Zoned) -> Report {
    let selection = Selection {
        filter,
        zone: clock.time_zone(),
        window: ReportWindow::new(filter.period, clock.datetime()),
    };
    let mut result = Report::default();
    let mut seen = HashSet::new();
    let mut previous_count = 0;

    for (repo, snapshot) in data.iter().enumerate() {
        if !matches_scope(&snapshot.repo, &filter.scope) {
            continue;
        }

        let before = result.rows.len();
        for (index, commit) in snapshot.commits.iter().enumerate() {
            // Filtering before deduplication keeps a selected clone's full history.
            if !matches_author(&commit.email, filter) || !seen.insert(commit.oid.as_str()) {
                continue;
            }

            let Some(time) = selection.local_time(commit.time) else {
                continue;
            };

            if selection.window.includes(time) {
                result.record_commit(repo, index, time, commit.merge);
            } else if !commit.merge && selection.window.includes_previous(time) {
                previous_count += 1;
            }
        }

        let count = result.rows.len() - before;
        if count > 0 {
            result.projects.push((repo, count));
        }

        for (index, event) in snapshot.events.iter().enumerate() {
            if selection.includes_event(event) {
                result.events.push((repo, index));
            }
        }
    }

    result.previous = selection.window.has_previous().then_some(previous_count);
    result.sort_activity(data);
    result.find_best_streak();
    result.analyze_files(data, filter.all_files);
    result
}

struct Selection<'a> {
    filter: &'a Filter,
    zone: &'a TimeZone,
    window: ReportWindow,
}

impl Selection<'_> {
    fn local_time(&self, seconds: i64) -> Option<DateTime> {
        let timestamp = Timestamp::from_second(seconds).ok()?;
        Some(self.zone.to_datetime(timestamp))
    }

    fn includes_event(&self, event: &crate::model::Event) -> bool {
        // A shared repository can have independent worktrees outside the folder.
        if let Scope::Folder(folder) = &self.filter.scope
            && !event.worktree.starts_with(folder)
        {
            return false;
        }

        if !matches_author(&event.email, self.filter) {
            return false;
        }

        self.local_time(event.time)
            .is_some_and(|time| self.window.includes(time))
    }
}

impl Report {
    fn record_commit(&mut self, repo: usize, index: usize, time: DateTime, merge: bool) {
        if merge {
            self.merges += 1;
            return;
        }

        let hour = time.hour() as usize;
        let weekday = time.weekday().to_monday_zero_offset() as usize;
        self.rows.push((repo, index));
        *self.days.entry(time.date()).or_default() += 1;
        self.hours[hour] += 1;
        self.weekdays[weekday] += 1;
    }

    fn sort_activity(&mut self, data: &[Snapshot]) {
        self.projects.sort_by_key(|&(_, count)| Reverse(count));
        self.rows
            .sort_by_key(|&(repo, index)| Reverse(data[repo].commits[index].time));
        self.events
            .sort_by_key(|&(repo, index)| Reverse(data[repo].events[index].time));
    }

    fn find_best_streak(&mut self) {
        let mut next = None;
        let mut run = 0;

        for &day in self.days.keys() {
            run = if next == Some(day) { run + 1 } else { 1 };
            if run > self.streak {
                self.streak = run;
                let offset = ((run - 1) as i64).days();
                self.streak_start = day.checked_sub(offset).ok();
            }
            next = day.tomorrow().ok();
        }
    }

    pub fn best_streak(&self) -> Option<Span> {
        let start = self.streak_start?;
        let offset = self.streak.checked_sub(1)?;
        let end = start.checked_add((offset as i64).days()).ok()?;
        Some(Span { start, end })
    }

    pub fn peak_hour(&self) -> Option<usize> {
        self.hours
            .iter()
            .enumerate()
            .rev()
            .filter(|(_, count)| **count != 0)
            .max_by_key(|(_, count)| **count)
            .map(|(hour, _)| hour)
    }

    pub fn largest_commit(&self) -> Option<usize> {
        self.sizes
            .iter()
            .enumerate()
            .rev()
            .max_by_key(|(_, size)| **size)
            .map(|(index, _)| index)
    }

    pub fn mean(&self) -> f64 {
        (self.added as f64 + self.deleted as f64) / self.rows.len().max(1) as f64
    }

    pub fn peak_day(&self) -> Option<(Date, usize)> {
        self.days
            .iter()
            .map(|(&day, &count)| (day, count))
            .max_by_key(|&(day, count)| (count, Reverse(day)))
    }

    fn analyze_files(&mut self, data: &[Snapshot], all_files: bool) {
        let mut files: HashMap<(usize, &str), usize> = HashMap::new();
        let mut languages: HashMap<&str, u64> = HashMap::new();

        for &(repo, index) in &self.rows {
            let mut size = 0;
            for change in &data[repo].commits[index].files {
                if !include_file(&change.path, all_files) {
                    continue;
                }

                *files.entry((repo, &change.path)).or_default() += 1;
                if change.binary || (change.added == 0 && change.deleted == 0) {
                    continue;
                }

                let lines = change.added + change.deleted;
                self.added += change.added;
                self.deleted += change.deleted;
                size += lines;
                *languages.entry(language(&change.path)).or_default() += lines;
            }
            self.sizes.push(size);
        }

        self.median = median(&self.sizes);
        self.files = files
            .into_iter()
            .map(|((repo, path), count)| (repo, path.into(), count))
            .collect();
        self.languages = languages
            .into_iter()
            .map(|(name, lines)| (name.into(), lines))
            .collect();

        self.files.sort_unstable_by(|a, b| {
            b.2.cmp(&a.2)
                .then_with(|| a.0.cmp(&b.0))
                .then_with(|| a.1.cmp(&b.1))
        });
        self.languages
            .sort_unstable_by(|a, b| b.1.cmp(&a.1).then_with(|| a.0.cmp(&b.0)));
    }
}

fn median(sizes: &[u64]) -> f64 {
    if sizes.is_empty() {
        return 0.0;
    }

    let mut sorted = sizes.to_vec();
    sorted.sort_unstable();
    let lower = sorted[(sorted.len() - 1) / 2];
    let upper = sorted[sorted.len() / 2];
    (lower as f64 + upper as f64) / 2.0
}
