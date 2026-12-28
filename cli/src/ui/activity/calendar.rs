use std::ops::Range;

use super::*;
use crate::model::Span as DateRange;

const WEEKDAY_LABELS_RU: [&str; 7] = ["Пн", "Вт", "Ср", "Чт", "Пт", "Сб", "Вс"];
const WEEKDAY_LABELS_EN: [&str; 7] = ["Mon", "Tue", "Wed", "Thu", "Fri", "Sat", "Sun"];
const MONTHS_RU: [&str; 12] = [
    "Янв", "Фев", "Мар", "Апр", "Май", "Июн", "Июл", "Авг", "Сен", "Окт", "Ноя", "Дек",
];
const MONTHS_EN: [&str; 12] = [
    "Jan", "Feb", "Mar", "Apr", "May", "Jun", "Jul", "Aug", "Sep", "Oct", "Nov", "Dec",
];

const COMPACT_TOTALS: usize = 5;
const TOTALS_WITH_BAR: usize = 13;
const DATED_WEEKS: usize = 10;
const EVENLY_SPACED_WEEKS: usize = 14;

pub(super) fn draw(frame: &mut Frame, app: &App, plot: Rect, ink: Ink, bounds: DateRange) {
    let calendar = Calendar::new(plot, bounds, app.day);

    calendar.draw_weekdays(frame, app, ink);
    calendar.draw_weeks(frame, app, ink);
}

struct Calendar {
    bounds: DateRange,
    first_monday: Date,
    week_count: usize,
    weeks: Range<usize>,
    weekdays: Range<usize>,
    labels: Rect,
    grid: Rect,
    totals: Rect,
}

impl Calendar {
    fn new(plot: Rect, bounds: DateRange, selected: Date) -> Self {
        let leading_days = bounds.start.weekday().to_monday_zero_offset();
        let first_monday = bounds.start.saturating_sub(leading_days.days());
        let week_index =
            |date: Date| (date - first_monday).get_days().max(0) as usize / DAYS_PER_WEEK;
        let week_count = week_index(bounds.end) + 1;

        let label_width = if plot.width < 60 { 3 } else { 4 };
        let available = usize::from(plot.width - label_width);
        let visible_weeks = week_count.min(available);
        let left_week = window(week_index(selected), week_count, visible_weeks);
        let totals_width = totals_width(available, visible_weeks);

        let selected_weekday = selected.weekday().to_monday_zero_offset() as usize;
        let visible_days = DAYS_PER_WEEK.min(usize::from(plot.height - 1));
        let first_day = window(selected_weekday, DAYS_PER_WEEK, visible_days);

        let height = visible_days as u16 + 1;
        let top = plot.y + (plot.height - height) / 2;
        let labels = Rect::new(plot.x, top, label_width, height);
        let grid = Rect::new(
            labels.right(),
            top,
            (available - totals_width) as u16,
            height,
        );
        let totals = Rect::new(grid.right(), top, totals_width as u16, height);

        Self {
            bounds,
            first_monday,
            week_count,
            weeks: left_week..left_week + visible_weeks,
            weekdays: first_day..first_day + visible_days,
            labels,
            grid,
            totals,
        }
    }

    fn draw_weekdays(&self, frame: &mut Frame, app: &App, ink: Ink) {
        let names = if app.settings.english {
            WEEKDAY_LABELS_EN
        } else {
            WEEKDAY_LABELS_RU
        };
        let selected = app.day.weekday().to_monday_zero_offset() as usize;
        let peak = app
            .report
            .weekdays
            .iter()
            .copied()
            .max()
            .unwrap_or_default();

        if self.totals.width > 0 {
            let title = if self.totals.width == COMPACT_TOTALS as u16 {
                app.t("Всего", "Total")
            } else {
                app.t("За период", "In period")
            };
            print(
                frame,
                self.totals.x,
                self.totals.y,
                self.totals.width,
                title,
                ink.muted,
            );
        }

        for (row, weekday) in self.weekdays.clone().enumerate() {
            let y = self.labels.y + 1 + row as u16;
            let color = if weekday == selected {
                ink.hot
            } else {
                ink.muted
            };
            print(frame, self.labels.x, y, 3, names[weekday], color);

            if self.totals.width > 0 {
                let count = app.report.weekdays[weekday];
                self.draw_total(frame, y, count, peak, ink);
            }
        }
    }

    fn draw_total(&self, frame: &mut Frame, y: u16, count: usize, peak: usize, ink: Ink) {
        let width = usize::from(self.totals.width);
        let value = number(count);
        let digits = value.width().min(width);

        if width == TOTALS_WITH_BAR {
            let bar_width = width.saturating_sub(digits + 1);
            let blocks = bar(count, peak, bar_width);
            print(frame, self.totals.x, y, bar_width as u16, blocks, ink.muted);
        }

        let left = self.totals.right() - digits as u16;
        print(frame, left, y, self.totals.width, value, ink.fg);
    }

    fn draw_weeks(&self, frame: &mut Frame, app: &App, ink: Ink) {
        let peak = app.report.peak_day().map_or(1, |(_, count)| count);
        let mut columns = WeekColumns::new(self);

        for (column, index) in self.weeks.clone().enumerate() {
            let days_from_start = (index * DAYS_PER_WEEK) as i64;
            let Ok(monday) = self.first_monday.checked_add(days_from_start.days()) else {
                break;
            };

            let label_day = if column == 0 {
                monday.max(self.bounds.start)
            } else {
                monday.saturating_add(6.days()).min(self.bounds.end)
            };

            let starts_month = columns.month != Some(label_day.month());
            columns.align(self, column, starts_month);
            if let Some(label) = self.heading(app, monday, label_day, starts_month, column) {
                columns.draw_label(frame, self.grid, &label, ink);
            }

            self.draw_cells(frame, app, ink, monday, &columns, peak);
            columns.month = Some(label_day.month());
            columns.x += columns.stride;
        }
    }

    fn heading(
        &self,
        app: &App,
        monday: Date,
        label_day: Date,
        starts_month: bool,
        column: usize,
    ) -> Option<String> {
        if self.week_count <= DATED_WEEKS {
            let first = monday.max(self.bounds.start);
            return Some(first.strftime("%d.%m").to_string());
        }
        if !starts_month {
            return None;
        }

        // Skip a partial month when it would obscure the next full heading.
        let clipped_left = self.weeks.start > 0 && column == 0;
        let single_column = usize::from(self.grid.width) / self.weeks.len() == 1;
        if clipped_left && single_column && monday.day() > 10 {
            return None;
        }

        let names = if app.settings.english {
            MONTHS_EN
        } else {
            MONTHS_RU
        };
        Some(names[(label_day.month() - 1) as usize].into())
    }

    fn draw_cells(
        &self,
        frame: &mut Frame,
        app: &App,
        ink: Ink,
        monday: Date,
        columns: &WeekColumns,
        peak: usize,
    ) {
        for (row, weekday) in self.weekdays.clone().enumerate() {
            let Ok(day) = monday.checked_add((weekday as i64).days()) else {
                break;
            };
            if !self.bounds.contains(day) {
                continue;
            }

            let commits = daily_count(app, day);
            let cell = DayCell::new(app, day, commits, peak, ink);
            let y = self.grid.y + 1 + row as u16;
            cell.draw(frame, columns.x, y, columns.stride);
        }
    }
}

fn totals_width(available: usize, visible_weeks: usize) -> usize {
    // Prefer square day cells over totals when both cannot fit.
    let cell_width = (available / visible_weeks).min(2);
    let spare = available - cell_width * visible_weeks;

    if spare > TOTALS_WITH_BAR {
        return TOTALS_WITH_BAR;
    }
    if spare > COMPACT_TOTALS {
        return COMPACT_TOTALS;
    }
    0
}

struct WeekColumns {
    x: u16,
    next_label: u16,
    month: Option<i8>,
    stride: u16,
    month_gap: u16,
}

impl WeekColumns {
    fn new(calendar: &Calendar) -> Self {
        let grid_width = usize::from(calendar.grid.width);
        let weeks = calendar.weeks.len();
        let stride = grid_width / weeks;

        let spare = grid_width % weeks;
        let month_slots = weeks / 4 + 1;
        let month_gap = if weeks >= 12 {
            (spare / month_slots).min(3)
        } else {
            0
        };

        let origin = calendar.grid.x;
        Self {
            x: origin,
            next_label: origin,
            month: None,
            stride: stride as u16,
            month_gap: month_gap as u16,
        }
    }

    fn align(&mut self, calendar: &Calendar, column: usize, starts_month: bool) {
        if calendar.week_count <= EVENLY_SPACED_WEEKS {
            let grid_width = usize::from(calendar.grid.width);
            self.x = calendar.grid.x + (column * grid_width / calendar.weeks.len()) as u16;
            return;
        }

        let remaining = calendar.weeks.len() - column;
        let required = remaining * usize::from(self.stride) + usize::from(self.month_gap);
        let available = calendar.grid.right().saturating_sub(self.x);
        if column > 0 && starts_month && usize::from(available) >= required {
            self.x += self.month_gap;
        }
    }

    fn draw_label(&mut self, frame: &mut Frame, grid: Rect, label: &str, ink: Ink) {
        let left = self.x.max(self.next_label);
        let end = left + label.width() as u16;
        if left > self.x + 1 || end > grid.right() {
            return;
        }

        print(frame, left, grid.y, grid.right() - left, label, ink.muted);
        self.next_label = end + 1;
    }
}

struct DayCell {
    day: Date,
    count: usize,
    marker: &'static str,
    style: Style,
}

impl DayCell {
    fn new(app: &App, day: Date, count: usize, peak: usize, ink: Ink) -> Self {
        const DENSITY: [&str; 5] = ["·", "░", "▒", "▓", "█"];

        let level = (4.0 * (count as f64 / peak as f64).sqrt()).ceil() as usize;
        let selected = day == app.day;
        let marker = if selected { "◆" } else { DENSITY[level] };

        let style = match (selected, app.focus) {
            (true, Focus::Content) => Style::new().fg(ink.hot).reversed().bold(),
            (true, _) => Style::new().fg(ink.hot).bold(),
            (false, _) if count == 0 => Style::new().fg(ink.border),
            (false, _) => Style::new().fg(ink.levels[level - 1]),
        };

        Self {
            day,
            count,
            marker,
            style,
        }
    }

    fn draw(&self, frame: &mut Frame, x: u16, y: u16, stride: u16) {
        let width = stride.min(3);
        let marks = self.marker.repeat(usize::from(width));
        if stride < 7 {
            print(frame, x, y, width, marks, self.style);
            return;
        }

        let date = self.day.strftime("%d");
        let text = if stride >= 12 {
            format!("{date}  {marks}  {}", number(self.count))
        } else {
            format!("{date} {marks}")
        };
        print(frame, x, y, stride - 1, text, self.style);
    }
}
