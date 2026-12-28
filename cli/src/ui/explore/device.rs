use super::*;
use crate::app::date;
use crate::model::Action;
use crate::stats;

const WORKTREE_MIN_COLS: u16 = 140;
const ACTION_NAMES: [&str; 3] = ["checkout", "rebase", "reset"];

pub(super) fn draw(frame: &mut Frame, app: &App, area: Rect, ink: Ink) {
    let mut counts = [0; ACTION_NAMES.len()];
    for &(repo, index) in &app.report.events {
        let kind = app.data[repo].events[index].kind;
        counts[kind as usize] += 1;
    }

    let height = summary_height(area, &counts);
    let summary = Rect { height, ..area };
    let history_rows = area.height - summary.height - 1;
    let history = Rect::new(area.x, summary.bottom(), area.width, history_rows);

    reflog_summary(frame, app, summary, ink, counts);
    timeline(frame, app, history, ink);

    let notice = if area.width < 60 {
        app.t(
            "Старые записи могли исчезнуть",
            "Old entries may have expired",
        )
    } else {
        app.t(
            "История reflog может быть неполной. Старые записи удаляются.",
            "Reflog may be incomplete. Old entries can expire.",
        )
    };
    line(frame, area, area.height - 1, notice, ink.hot);
}

fn summary_height(area: Rect, counts: &[usize]) -> u16 {
    const BORDER_ROWS: u16 = 2;
    if area.height >= 14 {
        return BORDER_ROWS + 3;
    }

    // Large counts need a separate line on narrow terminals.
    if area.width < 60 && counts.iter().any(|&count| count >= 1000) {
        return BORDER_ROWS + 2;
    }

    BORDER_ROWS + 1
}

fn reflog_dates(app: &App) -> String {
    let scope = &app.filter.scope;
    let ranges = app
        .data
        .iter()
        .filter(|snapshot| stats::matches_scope(&snapshot.repo, scope))
        .filter_map(|snapshot| snapshot.reflog_range);

    let first = ranges.clone().map(|(start, _)| start).min();
    let last = ranges.map(|(_, end)| end).max();
    match (first, last) {
        (Some(start), Some(end)) => format!("{} … {}", date(start).date(), date(end).date()),
        _ => "—".into(),
    }
}

fn reflog_summary(
    frame: &mut Frame,
    app: &App,
    area: Rect,
    ink: Ink,
    counts: [usize; ACTION_NAMES.len()],
) {
    let title = if area.width >= 60 {
        app.t("Локальные действия · reflog", "Local actions · reflog")
    } else {
        "reflog"
    };
    let dates = reflog_dates(app);
    let inner = panel(frame, area, ink, title, false, &dates);
    let body = inner.inner(Margin::new(1, 0));

    let width = body.width / ACTION_NAMES.len() as u16;
    let total = app.report.events.len().max(1);
    let count_style = Style::new().fg(ink.fg).bold();

    for (index, label) in ACTION_NAMES.iter().enumerate() {
        let x = body.x + width * index as u16;
        let column = Rect { x, width, ..body };
        let count = counts[index];
        let value = number(count);

        if column.height == 1 {
            line(frame, column, 0, format!("{label} {value}"), ink.good);
            continue;
        }

        line(frame, column, 0, label, ink.muted);
        line(frame, column, 1, value, count_style);

        if column.height >= 3 {
            let blocks = bar(count, total, usize::from(width - 2));
            line(frame, column, 2, blocks, ink.good);
        }
    }
}

fn timeline(frame: &mut Frame, app: &App, area: Rect, ink: Ink) {
    let events = &app.report.events;
    let focused = app.focus == Focus::Content;
    let title = app.t("Хронология", "Timeline");
    let counter = position(app.selected, events.len());
    let inner = panel(frame, area, ink, title, focused, &counter);
    let body = inner.inner(Margin::new(1, 0));

    if events.is_empty() {
        let message = if app.active() {
            app.t("Собираю историю…", "Reading Git history…")
        } else {
            app.t(
                "Нет действий для этих фильтров",
                "No events for these filters",
            )
        };
        line(frame, body, 0, message, ink.muted);
        return;
    }

    let columns = TimelineColumns::fit(body, area.width);
    let first = scroll(frame, body, ink, app.selected, events.len());
    let end = (first + usize::from(body.height)).min(events.len());
    for (row, index) in (first..end).enumerate() {
        columns.draw_row(frame, app, ink, row as u16, index);
    }
}

struct TimelineColumns {
    time_format: &'static str,
    timestamp: Rect,
    action: Rect,
    project: Rect,
    author: Option<Rect>,
    worktree: Option<Rect>,
}

impl TimelineColumns {
    fn fit(body: Rect, panel_cols: u16) -> Self {
        const AUTHOR_MIN_COLS: u16 = 80;
        const ACTION_COLS: u16 = 9; // "checkout" and a space.
        let (time_format, time_cols) = match panel_cols {
            0..60 => ("%y-%m-%d %R", 17),
            60..100 => ("%F %R", 20),
            _ => ("%F %T", 23),
        };

        let timestamp = Rect {
            width: time_cols,
            ..body
        };
        let action = Rect {
            x: timestamp.right(),
            width: ACTION_COLS,
            ..body
        };
        let remaining = body.right() - action.right();

        let show_path = panel_cols >= WORKTREE_MIN_COLS;
        let project_cols = if show_path {
            remaining / 4
        } else if panel_cols >= AUTHOR_MIN_COLS {
            remaining / 2
        } else {
            remaining
        };
        let project = Rect {
            x: action.right(),
            width: project_cols,
            ..body
        };

        let author = if panel_cols >= AUTHOR_MIN_COLS {
            let x = project.right() + 1;
            let width = if show_path {
                remaining / 3
            } else {
                body.right() - x
            };
            Some(Rect { x, width, ..body })
        } else {
            None
        };
        let worktree = if show_path && let Some(field) = author {
            let x = field.right() + 1;
            Some(Rect {
                x,
                width: body.right() - x,
                ..body
            })
        } else {
            None
        };

        Self {
            time_format,
            timestamp,
            action,
            project,
            author,
            worktree,
        }
    }

    fn draw_row(&self, frame: &mut Frame, app: &App, ink: Ink, row: u16, index: usize) {
        let (repo, event_index) = app.report.events[index];
        let event = &app.data[repo].events[event_index];
        let selected = app.focus == Focus::Content && index == app.selected;
        let style = ink.label(selected);

        let marker = if selected { "›" } else { " " };
        let stamp = date(event.time).strftime(self.time_format).to_string();
        line(
            frame,
            self.timestamp,
            row,
            format!("{marker} {stamp}"),
            style,
        );

        let action = ACTION_NAMES[event.kind as usize];
        let color = match event.kind {
            Action::Checkout => ink.good,
            Action::Rebase => ink.accent,
            Action::Reset => ink.hot,
        };
        line(frame, self.action, row, action, color);
        line(frame, self.project, row, app.project(repo), style);

        if let Some(author) = self.author {
            line(frame, author, row, &event.email, ink.muted);
        }
        if let Some(worktree) = self.worktree {
            let path = short_path(&event.worktree);
            line(frame, worktree, row, path, ink.muted);
        }
    }
}
