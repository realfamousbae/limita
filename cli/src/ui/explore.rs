mod analysis;
mod device;
mod projects;

use super::*;

pub(super) fn draw(frame: &mut Frame, app: &App, area: Rect, ink: Ink) {
    // Reflog events are independent of whether the filter matches any commits.
    match app.tab {
        3 => device::draw(frame, app, area, ink),
        _ if app.report.rows.is_empty() => empty(frame, app, area, ink),
        1 => projects::draw(frame, app, area, ink),
        _ => analysis::draw(frame, app, area, ink),
    }
}

fn empty(frame: &mut Frame, app: &App, area: Rect, ink: Ink) {
    let title = if app.tab == 1 {
        app.t("Проекты", "Projects")
    } else {
        app.t("Аналитика", "Analysis")
    };
    let focused = app.focus == Focus::Content;
    let inner = panel(frame, area, ink, title, focused, "");
    let body = inner.inner(Margin::new(1, 0));

    let message = if app.active() {
        app.t("Собираю историю…", "Reading Git history…")
    } else if app.data.is_empty() {
        app.t(
            "Нет репозиториев · [S] Настройки",
            "No repositories · [S] Settings",
        )
    } else {
        app.t("В выборке нет коммитов", "No commits for these filters")
    };
    let merge_label = app.t("Слияния", "Merges");
    let merges = format!("{merge_label}  {}", number(app.report.merges));
    let filters = app.t(
        "[P] Период  [F] Папка  [A] Автор",
        "[P] Period  [F] Folder  [A] Author",
    );

    line(frame, body, 1, message, ink.fg);
    line(frame, body, 3, merges, ink.muted);
    line(frame, body, 4, filters, ink.accent);
}

fn line(frame: &mut Frame, area: Rect, row: u16, text: impl AsRef<str>, style: impl Into<Style>) {
    if row < area.height {
        print(frame, area.x, area.y + row, area.width, text, style);
    }
}

fn pair(frame: &mut Frame, area: Rect, row: u16, label: &str, value: &str, ink: Ink) {
    if row >= area.height {
        return;
    }

    let y = area.y + row;
    let value_cols = (value.width() as u16).min(area.width.saturating_sub(2));
    let label_cols = area.width.saturating_sub(value_cols + 1);

    print(frame, area.x, y, label_cols, label, ink.fg);
    print(
        frame,
        area.right() - value_cols,
        y,
        value_cols,
        value,
        ink.good,
    );
}

fn position(selected: usize, total: usize) -> String {
    format!("{}/{}", (selected + 1).min(total), total)
}

// Keep the scroll thumb in the padding, so it never hides row contents.
fn scroll(frame: &mut Frame, body: Rect, ink: Ink, selected: usize, total: usize) -> usize {
    let visible = usize::from(body.height);
    let first = window(selected, total, visible);
    if total <= visible {
        return first;
    }

    let thumb_rows = (visible * visible / total).max(1);
    let travel = visible.saturating_sub(thumb_rows);
    let top = first * travel / (total - visible);
    let thumb = top..top + thumb_rows;

    for row in 0..visible {
        let (glyph, color) = if thumb.contains(&row) {
            ("┃", ink.accent)
        } else {
            ("│", ink.border)
        };
        print(frame, body.right(), body.y + row as u16, 1, glyph, color);
    }

    first
}
