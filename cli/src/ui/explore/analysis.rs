use std::cmp::Reverse;
use std::ops::Range;

use super::*;
use crate::app::{METRICS, Metric, analysis_columns};
use crate::model::Report;
use crate::tokens::Usage;

#[derive(Clone, Copy)]
enum TimeAxis {
    Hour,
    Weekday,
}

// Below this every row goes to the charts.
const AI_MIN_ROWS: u16 = 14;

fn ai_summary(app: &App, usage: &Usage) -> String {
    let mut parts = vec![format!(
        "{} {}",
        app.t("ИИ-токены", "AI tokens"),
        number(usage.tokens)
    )];
    if let Some(model) = &usage.model {
        parts.push(model.clone());
    }
    if let Some(hour) = usage.peak_hour {
        parts.push(format!("{} {hour:02}:00", app.t("Пик", "Peak")));
    }
    if !usage.complete {
        parts.push(app.t("Читаю журналы…", "Reading logs…").into());
    }
    parts.join("   ")
}

pub(super) fn draw(frame: &mut Frame, app: &App, area: Rect, ink: Ink) {
    let count = METRICS.len();
    let selected = app.selected.min(count - 1);
    let counter = position(selected, count);
    analysis_header(frame, app, area, ink, &counter);

    let mut grid = area.inner(Margin::new(0, 1));
    if area.height >= AI_MIN_ROWS
        && let Some(usage) = app.ai_usage()
    {
        line(frame, area, 1, ai_summary(app, &usage), ink.accent);
        grid.y += 1;
        grid.height -= 1;
    }
    for (index, tile) in metric_tiles(grid, count, selected) {
        let metric = METRICS[index];
        let title = format!("{}  {}", index + 1, metric_label(app, metric));
        let focused = app.focus == Focus::Content && index == selected;

        let inner = panel(frame, tile, ink, &title, focused, "");
        let body = inner.inner(Margin::new(1, 0));
        draw_metric(frame, app, body, ink, metric);
    }

    let filter = filter_label(app, area.width);
    let footer = format!("{filter}   [S] {}", app.t("Изменить", "Change"));
    line(frame, area, area.height - 1, footer, ink.muted);
}

fn metric_label(app: &App, metric: Metric) -> &'static str {
    match metric {
        Metric::Languages => app.t("Языки · строки", "Languages · lines"),
        Metric::Files => app.t("Частые файлы · коммиты", "Frequent files · commits"),
        Metric::Sizes => app.t("Размеры коммитов · строки", "Commit sizes · lines"),
        Metric::Hours => app.t("По часам", "By hour"),
        Metric::Weekdays => app.t("Дни недели", "Weekdays"),
        Metric::PeakDays => app.t("Рекордные дни", "Peak days"),
    }
}

fn draw_metric(frame: &mut Frame, app: &App, body: Rect, ink: Ink, metric: Metric) {
    match metric {
        Metric::Languages => languages(frame, app, body, ink),
        Metric::Files => frequent_files(frame, app, body, ink),
        Metric::Sizes => commit_sizes(frame, app, body, ink),
        Metric::Hours => activity(frame, app, body, ink, TimeAxis::Hour),
        Metric::Weekdays => activity(frame, app, body, ink, TimeAxis::Weekday),
        Metric::PeakDays => peak_days(frame, &app.report, body, ink),
    }
}

fn filter_label(app: &App, width: u16) -> &'static str {
    if app.filter.all_files {
        return app.t("Все файлы", "All files");
    }
    if width < 60 {
        return app.t("Фильтр файлов включён", "File filter on");
    }

    app.t(
        "Без сборок, зависимостей и lock-файлов",
        "Builds, dependencies and lock files excluded",
    )
}

fn analysis_header(frame: &mut Frame, app: &App, area: Rect, ink: Ink, counter: &str) {
    const COUNTER_COLS: u16 = 4;
    let report = &app.report;
    let net = report.added as i128 - report.deleted as i128;
    let delta = number(format_args!("{net:+}"));
    let mean = report.rows.len() as f64 / report.days.len().max(1) as f64;
    let average = if area.width < 80 {
        app.t("Комм./день", "Commits/day")
    } else {
        app.t("Коммитов за активный день", "Commits per active day")
    };

    let mut summary = format!("{} {delta}   {average} {mean:.1}", app.t("Строки", "Lines"));
    if area.width >= 60
        && let Some(previous) = report.previous
    {
        let label = app.t("Было", "Prev.");
        let before = number(previous);
        let now = number(report.rows.len());
        summary += &format!("    {label} {before} → {now}");
    }

    let summary_cols = area.width - COUNTER_COLS - 2;
    let counter_x = area.right() - COUNTER_COLS;
    print(frame, area.x, area.y, summary_cols, summary, ink.good);
    print(frame, counter_x, area.y, COUNTER_COLS, counter, ink.muted);
}

// Split at cumulative boundaries so rounding never loses the last cell.
fn partition(length: u16, parts: usize, index: usize) -> Range<u16> {
    let edge = |i: usize| (i * usize::from(length) / parts) as u16;
    edge(index)..edge(index + 1)
}

fn metric_tiles(grid: Rect, count: usize, selected: usize) -> impl Iterator<Item = (usize, Rect)> {
    const MIN_TILE_ROWS: u16 = 3; // Two borders and one data row.
    let columns = analysis_columns(grid.width);
    let rows = count / columns;
    let visible = rows.min(usize::from(grid.height / MIN_TILE_ROWS));
    let first = window(selected / columns, rows, visible);

    (0..visible * columns).map(move |slot| {
        let column = slot % columns;
        let x = partition(grid.width, columns, column);
        let y = partition(grid.height, visible, slot / columns);
        let gap = u16::from(column + 1 < columns);
        let tile = Rect::new(
            grid.x + x.start,
            grid.y + y.start,
            x.end - x.start - gap,
            y.end - y.start,
        );

        (first * columns + slot, tile)
    })
}

fn languages(frame: &mut Frame, app: &App, area: Rect, ink: Ink) {
    const MIN_LABEL_COLS: usize = 6;
    const MIN_BAR_COLS: usize = 8;
    const BAR_PADDING: usize = 2;

    let report = &app.report;
    let Some((_, largest)) = report.languages.first() else {
        line(frame, area, 0, app.t("Нет данных", "No data"), ink.muted);
        return;
    };

    let visible = report.languages.iter().take(usize::from(area.height));
    let widest = visible
        .clone()
        .map(|(name, _)| name.width())
        .max()
        .unwrap_or_default();
    let name_cols = widest.max(MIN_LABEL_COLS);
    let percent_cols = "  100.0%".len();
    let reserved = name_cols + number(largest).len() + percent_cols + 2 * BAR_PADDING;
    let bar_cols = usize::from(area.width).saturating_sub(reserved);

    let total_lines = (report.added + report.deleted).max(1) as f64;

    for (row, (lang, count)) in visible.enumerate() {
        let name = if lang == "Other" {
            app.t("Другое", "Other")
        } else {
            lang
        };
        let share = *count as f64 * 100.0 / total_lines;
        let value = format!("{}  {share:>5.1}%", number(count));
        pair(frame, area, row as u16, name, &value, ink);

        if bar_cols < MIN_BAR_COLS {
            continue;
        }

        let basis_points = (share * 100.0).round() as usize;
        let blocks = bar(basis_points, 10_000, bar_cols);
        let x = area.x + (name_cols + BAR_PADDING) as u16;
        print(
            frame,
            x,
            area.y + row as u16,
            bar_cols as u16,
            blocks,
            ink.accent,
        );
    }
}

fn frequent_files(frame: &mut Frame, app: &App, area: Rect, ink: Ink) {
    let report = &app.report;
    if report.files.is_empty() {
        line(frame, area, 0, app.t("Нет данных", "No data"), ink.muted);
        return;
    }

    let include_project = report.projects.len() > 1;
    for (row, (repo, path, count)) in (0..area.height).zip(&report.files) {
        let name = if include_project {
            format!("{}/{path}", app.project(*repo))
        } else {
            path.clone()
        };

        pair(frame, area, row, &name, &number(count), ink);
    }
}

fn commit_sizes(frame: &mut Frame, app: &App, area: Rect, ink: Ink) {
    let report = &app.report;
    let mean = format!("{:.1}", report.mean());
    let median = format!("{:.1}", report.median);
    let largest = report.sizes.iter().max().copied().unwrap_or_default();
    let maximum = number(largest);

    let mean_label = app.t("Среднее", "Mean");
    let median_label = app.t("Медиана", "Median");
    let max_label = app.t("Максимум", "Maximum");

    if area.height < 3 {
        let summary = format!("{mean_label} {mean}   {median_label} {median}");
        line(frame, area, 0, summary, ink.fg);
        pair(frame, area, 1, max_label, &maximum, ink);
        return;
    }

    pair(frame, area, 0, mean_label, &mean, ink);
    pair(frame, area, 1, median_label, &median, ink);
    pair(frame, area, 2, max_label, &maximum, ink);

    let added = format!("+{}", number(report.added));
    let deleted = format!("−{}", number(report.deleted));
    pair(frame, area, 4, app.t("Добавлено", "Added"), &added, ink);
    pair(frame, area, 5, app.t("Удалено", "Deleted"), &deleted, ink);
}

fn peak_days(frame: &mut Frame, report: &Report, area: Rect, ink: Ink) {
    let mut days: Vec<_> = report.days.iter().collect();
    days.sort_by_key(|&(_, count)| Reverse(*count));

    for (row, (day, count)) in (0..area.height).zip(days) {
        pair(frame, area, row, &day.to_string(), &number(count), ink);
    }
}

impl TimeAxis {
    fn label(self, app: &App, index: usize) -> String {
        if matches!(self, Self::Hour) {
            return format!("{index:02}");
        }

        let names = if app.settings.english {
            ["Mon", "Tue", "Wed", "Thu", "Fri", "Sat", "Sun"]
        } else {
            ["Пн", "Вт", "Ср", "Чт", "Пт", "Сб", "Вс"]
        };
        names[index].into()
    }

    fn show_tick(self, index: usize) -> bool {
        match self {
            Self::Hour => index.is_multiple_of(6) || index == 23,
            Self::Weekday => true,
        }
    }
}

fn activity(frame: &mut Frame, app: &App, area: Rect, ink: Ink, axis: TimeAxis) {
    let counts: &[usize] = match axis {
        TimeAxis::Hour => &app.report.hours,
        TimeAxis::Weekday => &app.report.weekdays,
    };
    // Match the summary's earliest peak when several bins tie.
    let peak = counts.iter().enumerate().rev().max_by_key(|(_, n)| *n);
    let Some((peak_index, &peak_count)) = peak else {
        return;
    };

    let max = peak_count.max(1);
    let chart_rows = area.height.saturating_sub(2).max(1);
    let tick_y = area.y + chart_rows;
    for (index, &count) in counts.iter().enumerate() {
        let bin = partition(area.width, counts.len(), index);
        let x = area.x + bin.start;
        let column = Rect::new(x, area.y, bin.end - bin.start, chart_rows);
        vertical_bar(frame, column, ink, count, max);

        if area.height < 3 || !axis.show_tick(index) {
            continue;
        }

        let label = axis.label(app, index);
        let left = x.min(area.right() - label.width() as u16);
        print(frame, left, tick_y, area.right() - left, label, ink.muted);
    }

    if area.height >= 2 {
        let mut name = axis.label(app, peak_index);
        if matches!(axis, TimeAxis::Hour) {
            name.push_str(":00");
        }
        let title = format!("{}  {name}", app.t("Пик", "Peak"));
        pair(frame, area, area.height - 1, &title, &number(max), ink);
    }
}

fn vertical_bar(frame: &mut Frame, column: Rect, ink: Ink, count: usize, max: usize) {
    const BLOCKS: [&str; 9] = [" ", "▁", "▂", "▃", "▄", "▅", "▆", "▇", "█"];
    const EIGHTHS: usize = 8;
    let baseline = column.bottom() - 1;
    if count == 0 {
        print(frame, column.x, baseline, 1, "·", ink.muted);
        return;
    }

    let color = if count == max { ink.hot } else { ink.accent };
    let bar_cols = usize::from(column.width.saturating_sub(1).max(1));
    let filled = (count * usize::from(column.height) * EIGHTHS).div_ceil(max);

    for level in 0..column.height {
        let remaining = filled.saturating_sub(usize::from(level) * EIGHTHS);
        if remaining == 0 {
            break;
        }

        let glyph = BLOCKS[remaining.min(EIGHTHS)].repeat(bar_cols);
        print(
            frame,
            column.x,
            baseline - level,
            column.width,
            glyph,
            color,
        );
    }
}
