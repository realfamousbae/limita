use super::*;
use crate::app::{RECORDS, Record};

const SIDE_BY_SIDE_WIDTH: u16 = 80;
const CALENDAR_ROWS: u16 = 10;
const RANKING_ROWS: u16 = 6;
const MIN_PANEL_ROWS: u16 = 4;

pub(super) fn draw(frame: &mut Frame, app: &App, area: Rect, ink: Ink) {
    if app.report.rows.is_empty() {
        empty(frame, app, area, ink);
        return;
    }

    let layout = Dashboard::measure(area);
    let focus_below = matches!(app.focus, Focus::Projects | Focus::Records);

    // Keep the focused list on screen even when the calendar fills the viewport.
    if focus_below && !layout.fits_all {
        draw_rankings(frame, app, area, ink);
        return;
    }

    draw_summary(frame, app, layout.summary, ink);
    super::activity::draw(frame, app, layout.calendar, ink);
    draw_below_calendar(frame, app, layout.rankings, ink);
}

struct Dashboard {
    summary: Rect,
    calendar: Rect,
    rankings: Rect,
    fits_all: bool,
}

impl Dashboard {
    fn measure(area: Rect) -> Self {
        let summary_rows = match (area.width, area.height) {
            (0..68, 15..) => 5,
            (0..68, _) => 2,
            (_, 14..) => 4,
            _ => 2,
        };

        let stacked = area.width < SIDE_BY_SIDE_WIDTH;
        let ranking_rows = if stacked {
            2 * RANKING_ROWS
        } else {
            RANKING_ROWS
        };
        let minimum = summary_rows + CALENDAR_ROWS + ranking_rows;

        let fits_all = area.height >= minimum;
        let spare = area.height.saturating_sub(minimum);
        let (summary_height, calendar_height, spacing) = if fits_all {
            Self::distribute_spare_rows(summary_rows, spare)
        } else {
            let available = area.height - summary_rows;
            (summary_rows, available.min(CALENDAR_ROWS + 3), 0)
        };

        let [summary, calendar, rankings] = Layout::vertical([
            Constraint::Length(summary_height),
            Constraint::Length(calendar_height),
            Constraint::Fill(1),
        ])
        .spacing(spacing)
        .areas(area);

        Self {
            summary,
            calendar,
            rankings,
            fits_all,
        }
    }

    fn distribute_spare_rows(summary: u16, spare: u16) -> (u16, u16, u16) {
        // Add both gutters together, keeping at least one spare row for data.
        let spacing = u16::from(spare >= 3);
        let remaining = spare - 2 * spacing;

        let extra_summary = u16::from(remaining >= 4);
        let extra_calendar = (remaining - extra_summary).min(2);

        (
            summary + extra_summary,
            CALENDAR_ROWS + extra_calendar,
            spacing,
        )
    }
}

fn draw_below_calendar(frame: &mut Frame, app: &App, area: Rect, ink: Ink) {
    if area.height == 0 {
        return;
    }

    if area.height < MIN_PANEL_ROWS {
        let hint = app.t(
            "[Tab] Проекты и рекорды ниже",
            "[Tab] Projects and records below",
        );
        print(frame, area.x + 1, area.y, area.width - 2, hint, ink.muted);
        return;
    }

    if area.width < SIDE_BY_SIDE_WIDTH && area.height < 2 * RANKING_ROWS {
        projects(frame, app, area, ink);
        return;
    }

    draw_rankings(frame, app, area, ink);
}

fn draw_rankings(frame: &mut Frame, app: &App, area: Rect, ink: Ink) {
    let stacked = area.width < SIDE_BY_SIDE_WIDTH;
    let min_stacked_height = MIN_PANEL_ROWS + RANKING_ROWS;
    if stacked && area.height < min_stacked_height {
        match app.focus {
            Focus::Records => records(frame, app, area, ink),
            _ => projects(frame, app, area, ink),
        }
        return;
    }

    let layout = if stacked {
        Layout::vertical([Constraint::Fill(1), Constraint::Length(RANKING_ROWS)])
    } else {
        Layout::horizontal([Constraint::Fill(1), Constraint::Fill(1)]).spacing(1)
    };

    let [project_list, highlights] = layout.areas(area);
    projects(frame, app, project_list, ink);
    records(frame, app, highlights, ink);
}

fn empty(frame: &mut Frame, app: &App, area: Rect, ink: Ink) {
    let focused = app.focus == Focus::Content;
    let title = app.t("Активность", "Activity");
    let body = panel(frame, area, ink, title, focused, "");

    let (message, hint) = empty_message(app);
    let middle = body.y + body.height / 2;
    let line = |y| Rect::new(body.x, y, body.width, 1);

    frame.render_widget(Line::from(message).centered().fg(ink.fg), line(middle - 2));
    frame.render_widget(Line::from(hint).centered().fg(ink.accent), line(middle));

    if app.report.merges > 0 {
        let label = app.t("Слияния", "Merges");
        let merges = format!("{label}  {}", number(app.report.merges));
        frame.render_widget(
            Line::from(merges).centered().fg(ink.muted),
            line(middle + 1),
        );
    }
}

fn empty_message(app: &App) -> (&'static str, &'static str) {
    if app.active() {
        return (
            app.t("Собираю историю…", "Reading Git history…"),
            app.t("[I] Источники данных", "[I] Data sources"),
        );
    }

    if app.data.is_empty() {
        return (
            app.t("Нет репозиториев", "No repositories"),
            app.t(
                "[S] Добавить папку   [R] Обновить",
                "[S] Add folder   [R] Refresh",
            ),
        );
    }

    (
        app.t("Нет коммитов в выборке", "No commits for these filters"),
        app.t(
            "[P] Период   [F] Папка   [A] Автор",
            "[P] Period   [F] Folder   [A] Author",
        ),
    )
}

fn comparison(app: &App) -> String {
    let Some(previous) = app.report.previous else {
        return String::new();
    };

    let change = app.report.rows.len() as i128 - previous as i128;
    let amount = if previous == 0 {
        format!("+{}", number(change))
    } else {
        let percent = change as f64 * 100.0 / previous as f64;
        format!("{percent:+.1}%")
    };

    let baseline = match app.filter.period {
        Period::Year(_) => app.t("к прошлому году", "vs last year"),
        Period::Month(_) => app.t("к прошлому месяцу", "vs last month"),
        Period::Quarter(_) => app.t("к прошлому кварталу", "vs last quarter"),
        Period::Day(_) => app.t("к прошлому дню", "vs previous day"),
        Period::Week(_) => app.t("к прошлой неделе", "vs last week"),
        _ => app.t("к прошлому периоду", "vs previous period"),
    };

    format!("{amount} {baseline}")
}

fn summary_title(app: &App) -> &'static str {
    match app.filter.period {
        Period::Day(_) => app.t("Итоги дня", "Day in review"),
        Period::Week(_) => app.t("Итоги недели", "Week in review"),
        Period::Month(_) => app.t("Итоги месяца", "Month in review"),
        Period::Quarter(_) => app.t("Итоги квартала", "Quarter in review"),
        Period::Year(_) => app.t("Итоги года", "Year in review"),
        _ => app.t("Итоги", "Summary"),
    }
}

fn draw_summary(frame: &mut Frame, app: &App, area: Rect, ink: Ink) {
    let inner = if area.height == 2 {
        area
    } else {
        let title = summary_title(app);
        let change = comparison(app);
        panel(frame, area, ink, title, false, &change)
    };

    let body = inner.inner(Margin::new(1, 0));
    if area.width < 60 || body.width < 64 {
        compact_summary(frame, app, body, ink);
        return;
    }

    summary_columns(frame, app, body, ink);
    line_totals(frame, app, body, ink);
}

fn compact_summary(frame: &mut Frame, app: &App, body: Rect, ink: Ink) {
    let report = &app.report;
    let half = body.width / 2;
    let right = body.x + half;
    let strong = Style::new().bold();

    let commits = format!(
        "{}  {}",
        app.t("Коммиты", "Commits"),
        number(report.rows.len())
    );
    let days = format!("{}  {}", app.t("Дней", "Days"), number(report.days.len()));
    print(frame, body.x, body.y, half, commits, strong);
    print(frame, right, body.y, body.width - half, days, strong);

    if body.height > 2 {
        let projects = format!(
            "{}  {}",
            app.t("Проекты", "Projects"),
            number(report.projects.len())
        );
        let merges = format!("{}  {}", app.t("Слияния", "Merges"), number(report.merges));
        print(frame, body.x, body.y + 1, half, projects, ink.fg);
        print(frame, right, body.y + 1, body.width - half, merges, ink.fg);
    }

    let last = body.bottom() - 1;
    let added = format!("+{}", number(report.added));
    let deleted = format!("−{}", number(report.deleted));
    print(frame, body.x, last, half, added, ink.good);
    print(frame, right, last, body.width - half, deleted, ink.bad);
}

const SUMMARY_COLUMNS: u16 = 4;

fn summary_columns(frame: &mut Frame, app: &App, body: Rect, ink: Ink) {
    let report = &app.report;
    let days = app.t("Активных дней", "Active days");
    let short_days = app.t("Дней", "Days");
    let commits = app.t("Коммиты", "Commits");
    let projects = app.t("Проекты", "Projects");
    let merges = app.t("Слияния", "Merges");

    let columns = [
        (commits, commits, report.rows.len()),
        (days, short_days, report.days.len()),
        (projects, projects, report.projects.len()),
        (merges, merges, report.merges),
    ];

    let width = body.width / SUMMARY_COLUMNS;
    for (index, (label, short_label, count)) in columns.into_iter().enumerate() {
        let x = body.x + index as u16 * width;
        let value = number(count);
        let strong = Style::new().bold();

        if body.height >= 3 {
            print(frame, x, body.y, width - 1, label, ink.muted);
            print(frame, x, body.y + 1, width - 1, value, strong);
            continue;
        }

        let mut text = format!("{label}  {value}");
        if text.width() + 2 > usize::from(width) {
            text = format!("{short_label} {value}");
        }
        print(frame, x, body.y, width - 1, text, strong);
    }
}

fn line_totals(frame: &mut Frame, app: &App, body: Rect, ink: Ink) {
    let report = &app.report;
    let width = body.width / SUMMARY_COLUMNS;
    let y = body.bottom() - 1;

    let unit = app.t("строк", "lines");
    let added = format!("+{} {unit}", number(report.added));
    let deleted = format!("−{} {unit}", number(report.deleted));
    print(frame, body.x, y, width - 1, added, ink.good);
    print(frame, body.x + width, y, width - 1, deleted, ink.bad);

    let per_day = report.rows.len() as f64 / report.days.len().max(1) as f64;
    let label = app.t("В активный день", "Per active day");
    let average = format!("{label}  {per_day:.1}");
    print(
        frame,
        body.x + 2 * width,
        y,
        body.width - 2 * width,
        average,
        ink.muted,
    );

    if body.width >= 104 {
        let hint = app.t("[C] Все коммиты", "[C] All commits");
        print(frame, body.x + 3 * width, y, width, hint, ink.accent);
    }
}

fn projects(frame: &mut Frame, app: &App, area: Rect, ink: Ink) {
    let ranking = &app.report.projects;
    let Some(&(_, peak)) = ranking.first() else {
        return;
    };

    let focused = app.focus == Focus::Projects;
    let position = if focused {
        format!("{} / {}", app.dashboard_project + 1, ranking.len())
    } else {
        app.t("[2] Все", "[2] All").into()
    };

    let title = app.t("Главные проекты", "Top projects");
    let inner = panel(frame, area, ink, title, focused, &position);
    let body = inner.inner(Margin::new(1, 0));
    let columns = ProjectColumns::new(body, peak);

    let rows = usize::from(body.height);
    let first = window(app.dashboard_project, ranking.len(), rows);
    for (index, &(repo, count)) in ranking.iter().enumerate().skip(first).take(rows) {
        let y = body.y + (index - first) as u16;
        let selected = focused && index == app.dashboard_project;
        let entry = ProjectEntry {
            name: app.project(repo),
            count,
            selected,
        };

        columns.draw(frame, y, ink, entry, app.report.rows.len());
    }
}

struct ProjectEntry {
    name: String,
    count: usize,
    selected: bool,
}

struct ProjectColumns {
    body: Rect,
    peak: usize,
    name_width: u16,
    count_width: u16,
    share_width: u16,
    bar_width: u16,
}

impl ProjectColumns {
    fn new(body: Rect, peak: usize) -> Self {
        let name_width = body.width * 2 / 5;
        let count_width = number(peak).width().max(4) as u16;
        let share_width = if body.width >= 50 { 9 } else { 0 };

        let reserved = name_width + count_width + share_width + 4;
        let bar_width = body.width.saturating_sub(reserved);

        Self {
            body,
            peak,
            name_width,
            count_width,
            share_width,
            bar_width,
        }
    }

    fn draw(&self, frame: &mut Frame, y: u16, ink: Ink, entry: ProjectEntry, total: usize) {
        let label = ink.label(entry.selected);
        if entry.selected {
            let row = Rect::new(self.body.x, y, self.body.width, 1);
            frame.buffer_mut().set_style(row, label);
            print(frame, row.x, y, 1, "›", label);
        }

        let name_x = self.body.x + 2;
        print(frame, name_x, y, self.name_width - 1, entry.name, label);

        let fill = if entry.selected {
            label
        } else {
            Style::new().fg(ink.heat)
        };
        let blocks = bar(entry.count, self.peak, usize::from(self.bar_width));
        print(
            frame,
            name_x + self.name_width,
            y,
            self.bar_width,
            blocks,
            fill,
        );

        let count = number(entry.count);
        let count_x = self.body.right() - self.share_width - count.width() as u16;
        print(frame, count_x, y, self.count_width, count, label);

        if self.share_width > 0 {
            let share = 100.0 * entry.count as f64 / total as f64;
            let share_x = self.body.right() - self.share_width;
            print(
                frame,
                share_x,
                y,
                self.share_width,
                format!("{share:>8.1}%"),
                label,
            );
        }
    }
}

struct Highlight {
    title: &'static str,
    value: String,
    detail: String,
}

impl Highlight {
    fn for_record(record: Record, app: &App) -> Option<Self> {
        let report = &app.report;
        let (title, value, detail) = match record {
            Record::Streak => {
                let span = report.best_streak()?;
                let range = format!("{} — {}", span.start, span.end);
                (
                    app.t("Серия дней", "Day streak"),
                    number(report.streak),
                    range,
                )
            }
            Record::Day => {
                let (day, count) = report.peak_day()?;
                let value = format!("{}   {}", day.strftime("%d.%m"), number(count));
                let detail = format!("{}  {day}", app.t("Коммиты за", "Commits on"));
                (app.t("Лучший день", "Peak day"), value, detail)
            }
            Record::Hour => {
                let hour = report.peak_hour()?;
                let value = format!("{hour:02}:00   {}", number(report.hours[hour]));
                let detail = app.t("Местное время", "Local time").into();
                (app.t("Пиковый час", "Peak hour"), value, detail)
            }
            Record::Commit => {
                let index = report.largest_commit()?;
                let (project, commit) = report.rows[index];
                let oid = &app.data[project].commits[commit].oid;

                let value = format!("{} {}", number(report.sizes[index]), app.t("стр.", "lines"));
                let detail = format!("{}  {oid:.9}", app.project(project));
                (app.t("Макс. коммит", "Largest commit"), value, detail)
            }
        };
        Some(Self {
            title,
            value,
            detail,
        })
    }

    fn draw(&self, frame: &mut Frame, row: Rect, ink: Ink, selected: bool) {
        let label = ink.label(selected);
        if selected {
            let line = Rect::new(row.x, row.y, row.width, 1);
            frame.buffer_mut().set_style(line, label);
            print(frame, row.x, row.y, 1, "›", label);
        }

        let width = (self.value.width() as u16).min(row.width - 3);
        print(
            frame,
            row.x + 2,
            row.y,
            row.width - width - 3,
            self.title,
            label,
        );
        print(frame, row.right() - width, row.y, width, &self.value, label);

        if row.height >= 2 {
            print(
                frame,
                row.x + 2,
                row.y + 1,
                row.width - 2,
                &self.detail,
                ink.muted,
            );
        }
    }
}

fn records(frame: &mut Frame, app: &App, area: Rect, ink: Ink) {
    let focused = app.focus == Focus::Records;
    let title = app.t("Рекорды", "Highlights");
    let inner = panel(frame, area, ink, title, focused, "");
    let body = inner.inner(Margin::new(1, 0));

    let row_height = (body.height / RECORDS.len() as u16).clamp(1, 3);
    let first = window(
        app.dashboard_record,
        RECORDS.len(),
        usize::from(body.height),
    );
    let mut row = Rect::new(body.x, body.y, body.width, row_height);

    for (index, &record) in RECORDS.iter().enumerate().skip(first) {
        if row.y >= body.bottom() {
            break;
        }

        if let Some(highlight) = Highlight::for_record(record, app) {
            let selected = focused && index == app.dashboard_record;
            highlight.draw(frame, row, ink, selected);
            row.y += row_height;
        }
    }
}
