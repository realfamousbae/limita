use super::*;
use crate::app::date;
use crate::model::Commit;

const PROJECT_PREVIEW_COLS: u16 = 100;
const PROJECT_BARS_COLS: u16 = 60;

pub(super) fn draw(frame: &mut Frame, app: &App, area: Rect, ink: Ink) {
    if area.width < PROJECT_PREVIEW_COLS {
        project_table(frame, app, area, ink);
        return;
    }

    // Three fifths for the ranking, then a one-column gutter.
    let width = area.width / 5 * 3;
    let table = Rect { width, ..area };
    let start = table.right() + 1;
    let details = Rect::new(start, area.y, area.right() - start, area.height);

    project_table(frame, app, table, ink);
    if let Some(&(repo, count)) = app.report.projects.get(app.selected) {
        preview(frame, app, details, ink, repo, count);
    }
}

struct ProjectColumns {
    name: Rect,
    bar: Rect,
    totals: Rect,
    count_cols: usize,
}

impl ProjectColumns {
    fn fit(table: Rect, largest: usize, panel_cols: u16) -> Self {
        const SHARE_COLS: u16 = 9; // Three spaces and "100.0%".
        const MIN_COUNT_COLS: usize = 7;
        const MAX_BAR_COLS: u16 = 44;

        let count_cols = number(largest).len().max(MIN_COUNT_COLS);
        let totals_cols = count_cols as u16 + SHARE_COLS;
        let bar_cols = if panel_cols < PROJECT_BARS_COLS {
            0
        } else {
            (table.width / 3).min(MAX_BAR_COLS)
        };

        let name_cols = table.width.saturating_sub(bar_cols + totals_cols + 1);
        let name = Rect {
            width: name_cols,
            ..table
        };
        let bar = Rect {
            x: name.right(),
            width: bar_cols,
            ..table
        };
        let totals = Rect {
            x: table.right() - totals_cols,
            width: totals_cols,
            ..table
        };

        Self {
            name,
            bar,
            totals,
            count_cols,
        }
    }

    fn header(&self, frame: &mut Frame, app: &App, ink: Ink) {
        let name = app.t("  №   Репозиторий", "  #   Repository");
        let totals = app.t("Коммиты    Доля", "Commits   Share");

        line(frame, self.name, 0, name, ink.muted);
        line(frame, self.totals, 0, totals, ink.muted);
    }

    fn draw_row(&self, frame: &mut Frame, app: &App, ink: Ink, row: u16, rank: usize) {
        let report = &app.report;
        let (repo, count) = report.projects[rank];
        let selected = app.focus == Focus::Content && app.selected == rank;
        let marker = if selected { "›" } else { " " };
        let project = app.project(repo);
        let label = format!("{marker} {:>2}  {project} ", rank + 1);
        line(frame, self.name, row, label, ink.label(selected));

        if self.bar.width > 0 {
            let largest = report.projects[0].1;
            let blocks = bar(count, largest, usize::from(self.bar.width));
            line(frame, self.bar, row, blocks, ink.good);
        }

        let share = count as f64 * 100.0 / report.rows.len() as f64;
        let count = number(count);
        let totals = format!("{count:>width$}   {share:>5.1}%", width = self.count_cols);
        let color = if selected { ink.accent } else { ink.fg };
        line(frame, self.totals, row, totals, color);
    }
}

fn project_table(frame: &mut Frame, app: &App, area: Rect, ink: Ink) {
    let projects = &app.report.projects;
    let focused = app.focus == Focus::Content;
    let title = if area.width < PROJECT_BARS_COLS {
        app.t("Проекты", "Projects")
    } else {
        app.t("Проекты по коммитам", "Projects by commits")
    };
    let counter = position(app.selected, projects.len());
    let inner = panel(frame, area, ink, title, focused, &counter);
    let mut list = inner.inner(Margin::new(1, 0));

    let largest = projects.first().map_or(0, |row| row.1);
    let columns = ProjectColumns::fit(list, largest, area.width);
    let header_rows = u16::from(list.height >= 8);
    if header_rows > 0 {
        columns.header(frame, app, ink);
        list.y += header_rows;
        list.height -= header_rows;
    }

    let first = scroll(frame, list, ink, app.selected, projects.len());
    let end = (first + usize::from(list.height)).min(projects.len());
    for (offset, rank) in (first..end).enumerate() {
        columns.draw_row(frame, app, ink, header_rows + offset as u16, rank);
    }
}

fn project_commits(
    app: &App,
    repo: usize,
) -> impl DoubleEndedIterator<Item = (&Commit, u64)> + Clone {
    let snapshot = &app.data[repo];
    let entries = app.report.rows.iter().zip(&app.report.sizes);

    entries.filter_map(move |(&(index, commit), &size)| {
        if index != repo {
            return None;
        }
        Some((&snapshot.commits[commit], size))
    })
}

fn preview(frame: &mut Frame, app: &App, area: Rect, ink: Ink, repo: usize, count: usize) {
    let title = app.t("Выбранный проект", "Selected project");
    let inner = panel(frame, area, ink, title, false, "[Enter]");
    let body = inner.inner(Margin::new(1, 0));
    let heading = Style::new().fg(ink.accent).bold();
    line(frame, body, 0, app.project(repo), heading);

    let paths = &app.data[repo].repo.paths;
    let selected_path = match &app.filter.scope {
        Scope::Folder(folder) => paths.iter().find(|path| path.starts_with(folder)),
        _ => paths.first(),
    };
    if let Some(path) = selected_path {
        line(frame, body, 1, short_path(path), ink.muted);
    }

    // Report rows run newest first. Seek from both ends without collecting them.
    let commits = project_commits(app, repo);
    let mut bounds = commits.clone();
    if let Some((latest, _)) = bounds.next() {
        let earliest = bounds
            .next_back()
            .map_or(latest.time, |(commit, _)| commit.time);
        let start = date(earliest).date();
        let end = date(latest.time).date();
        let range = format!("{start} — {end}");
        line(frame, body, 3, range, ink.fg);
    }

    let share = 100.0 * count as f64 / app.report.rows.len() as f64;
    let share_label = format!("{share:.1}%");
    pair(
        frame,
        body,
        4,
        app.t("Коммиты", "Commits"),
        &number(count),
        ink,
    );
    pair(frame, body, 5, app.t("Доля", "Share"), &share_label, ink);

    if body.height < 9 {
        return;
    }

    let file_limit = if area.width >= 55 { 7 } else { 4 };
    let next_row = preview_files(frame, app, body, ink, repo, file_limit);
    let title_row = next_row + 1;
    let first_commit = title_row + 1;
    if first_commit >= body.height {
        return;
    }

    let recent = app.t("Последние коммиты · строки", "Recent commits · lines");
    line(frame, body, title_row, recent, ink.accent);
    for (row, (commit, size)) in (first_commit..body.height).zip(commits) {
        let stamp = date(commit.time).strftime("%F %R").to_string();
        let label = format!("{stamp}  {:.8}", commit.oid);
        pair(frame, body, row, &label, &number(size), ink);
    }
}

fn preview_files(
    frame: &mut Frame,
    app: &App,
    body: Rect,
    ink: Ink,
    repo: usize,
    limit: u16,
) -> u16 {
    const TITLE_ROW: u16 = 7;
    let mut files = app
        .report
        .files
        .iter()
        .filter(|(index, _, _)| *index == repo)
        .peekable();
    if files.peek().is_none() {
        return TITLE_ROW;
    }

    let title = app.t("Частые файлы", "Frequent files");
    line(frame, body, TITLE_ROW, title, ink.accent);

    let mut row = TITLE_ROW + 1;
    let capacity = limit.min(body.height - row);
    for (_, path, count) in files.take(usize::from(capacity)) {
        let frequency = format!("{} ×", number(count));
        pair(frame, body, row, path, &frequency, ink);
        row += 1;
    }

    row
}
