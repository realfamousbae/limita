mod calendar;

use jiff::{ToSpan, civil::Date};

use super::*;

const DAYS_PER_WEEK: usize = 7;
const LEGEND_MIN_WIDTH: u16 = 64;
const HINT_MIN_WIDTH: u16 = 54;

pub(super) fn draw(frame: &mut Frame, app: &App, area: Rect, ink: Ink) {
    let bounds = app.bounds();
    let days = (bounds.end - bounds.start).get_days() as usize + 1;

    let plot = draw_panel(frame, app, area, ink, days);
    draw_selected_day(frame, app, plot, ink);

    match days {
        1 => draw_hours(frame, app, plot, ink),
        2..=DAYS_PER_WEEK => draw_days(frame, app, plot, ink, bounds.start, days),
        _ => calendar::draw(frame, app, plot, ink, bounds),
    }
}

fn draw_panel(frame: &mut Frame, app: &App, area: Rect, ink: Ink, days: usize) -> Rect {
    let title = match days {
        1 => app.t("По часам", "By hour"),
        2..=DAYS_PER_WEEK => app.t("По дням", "By day"),
        _ => app.t("Активность", "Activity"),
    };

    let show_legend = days > DAYS_PER_WEEK && area.width >= LEGEND_MIN_WIDTH;
    let legend = if show_legend {
        app.t("Меньше ·░▒▓█ Больше", "Less ·░▒▓█ More")
    } else {
        ""
    };

    let focused = app.focus == Focus::Content;
    let inner = panel(frame, area, ink, title, focused, legend);
    inner.inner(Margin::new(1, 0))
}

fn daily_count(app: &App, date: Date) -> usize {
    app.report.days.get(&date).copied().unwrap_or_default()
}

fn draw_selected_day(frame: &mut Frame, app: &App, plot: Rect, ink: Ink) {
    let commits = daily_count(app, app.day);
    let label = app.t("Коммиты", "Commits");
    let status = format!(" {}   {label} {} ", app.day, number(commits));
    let color = if app.focus == Focus::Content {
        ink.hot
    } else {
        ink.muted
    };

    // The lower border doubles as a status line on compact terminals.
    let footer_y = plot.bottom();
    print(frame, plot.x, footer_y, plot.width, status, color);

    if plot.width < HINT_MIN_WIDTH {
        return;
    }

    let prompt = if commits == 0 {
        app.t("Нет коммитов за день", "No commits that day")
    } else {
        app.t("[Tab] К проектам", "[Tab] To projects")
    };

    let width = prompt.width() as u16 + 2;
    let left = plot.right() - width;
    print(
        frame,
        left,
        footer_y,
        width,
        format!(" {prompt} "),
        ink.muted,
    );
}

fn draw_hours(frame: &mut Frame, app: &App, plot: Rect, ink: Ink) {
    let counts = &app.report.hours;
    let peak = app.report.peak_hour().unwrap_or_default();
    let scale = counts[peak].max(1);

    // Allow room for the two-digit hour and one separating column.
    let label_step = if plot.width < 3 * counts.len() as u16 {
        3
    } else {
        1
    };
    for (hour, &count) in counts.iter().enumerate() {
        let column = column_area(plot, hour, counts.len());
        let color = if hour == peak { ink.hot } else { ink.heat };
        draw_bar(frame, column, count, scale, color, ink.fg);

        if hour.is_multiple_of(label_step) {
            let label = format!("{hour:02}");
            draw_axis_label(frame, column, plot.right(), &label, ink.muted.into());
        }
    }
}

fn draw_days(frame: &mut Frame, app: &App, plot: Rect, ink: Ink, start: Date, days: usize) {
    let peak = app.report.peak_day().map_or(1, |(_, count)| count);
    for index in 0..days {
        let date = start + (index as i64).days();
        let column = column_area(plot, index, days);
        let selected = app.day == date;
        let color = if selected { ink.hot } else { ink.heat };
        draw_bar(frame, column, daily_count(app, date), peak, color, ink.fg);

        let format = if column.width >= 6 { "%d.%m" } else { "%d" };
        let label = date.strftime(format).to_string();
        let style = if selected {
            ink.label(app.focus == Focus::Content)
        } else {
            Style::new().fg(ink.muted)
        };

        draw_axis_label(frame, column, plot.right(), &label, style);
    }
}

fn column_area(plot: Rect, index: usize, columns: usize) -> Rect {
    // Round the edges independently so a partial last column never spills.
    let edge = |i: usize| plot.x + (i * usize::from(plot.width) / columns) as u16;
    let left = edge(index);
    let width = edge(index + 1) - left;

    Rect::new(left, plot.y, width, plot.height)
}

fn draw_bar(frame: &mut Frame, column: Rect, count: usize, peak: usize, fill: Color, text: Color) {
    const MAX_BAR_WIDTH: u16 = 8;
    const LABEL_ROWS: u16 = 2;

    if count == 0 {
        return;
    }

    let available = column.height.saturating_sub(LABEL_ROWS);
    let height = (count * usize::from(available)).div_ceil(peak) as u16;
    let baseline = column.bottom() - 1;

    let width = column.width.saturating_sub(1).clamp(1, MAX_BAR_WIDTH);
    let left = column.x + (column.width - width) / 2;
    let blocks = "█".repeat(usize::from(width));

    for y in baseline - height..baseline {
        print(frame, left, y, width, &blocks, fill);
    }

    let value = number(count);
    let value_width = value.width() as u16;
    if value_width <= column.width {
        let x = column.x + (column.width - value_width) / 2;
        print(frame, x, baseline - height - 1, column.width, value, text);
    }
}

fn draw_axis_label(frame: &mut Frame, column: Rect, right: u16, label: &str, style: Style) {
    let padding = column.width.saturating_sub(label.width() as u16) / 2;
    let x = column.x + padding;
    print(frame, x, column.bottom() - 1, right - x, label, style);
}
