use super::*;

pub(super) fn draw(frame: &mut Frame, app: &App, view: &Viewer, area: Rect, ink: Ink, split: bool) {
    let labels = Rect::new(area.x, area.y, area.width, 1);
    let body = Rect::new(area.x, area.y + 1, area.width, area.height - 1);

    let total = view.patch.row_count(split);
    if total == 0 {
        empty(frame, app, view, body, ink);
        if view.searching {
            search(frame, app, view, labels, ink);
        }
        return;
    }

    draw_labels(frame, app, view, labels, ink, split);

    let terminal = frame.area();
    let first = view.top(terminal.width, terminal.height);
    let end = total.min(first + usize::from(body.height));
    let visible: Vec<_> = (first..end).map(|row| view.patch.row(split, row)).collect();
    let page = Page {
        view,
        ink,
        digits: gutter_digits(&view.patch, &visible),
    };

    for (offset, row) in visible.into_iter().enumerate() {
        let line = Rect::new(body.x, body.y + offset as u16, body.width, 1);
        page.draw_row(frame, line, row);
    }

    draw_scrollbar(frame, body, ink, first, total);
}

fn empty(frame: &mut Frame, app: &App, view: &Viewer, body: Rect, ink: Ink) {
    let message = match view.status {
        Status::Done => app.t("Нет изменений", "No changes"),
        Status::Failed(error) => failure(app, error),
        Status::Cancelled => app.t("Загрузка прервана", "Loading stopped"),
        Status::Loading => app.t("Читаю изменения…", "Reading changes…"),
        Status::Paused => app.t("[L] Загрузить остаток", "[L] Load the rest"),
    };

    let middle = body.y + body.height / 2;
    let line = Rect::new(body.x, middle, body.width, 1);
    let text = clip(message, usize::from(body.width));
    frame.render_widget(Line::from(text).centered().fg(ink.hot), line);
}

fn draw_scrollbar(frame: &mut Frame, body: Rect, ink: Ink, first: usize, total: usize) {
    let visible = usize::from(body.height);
    if total <= visible {
        return;
    }

    let size = (visible * visible / total).max(1);
    let top = first * (visible - size) / (total - visible);
    for offset in top..top + size {
        print(
            frame,
            body.right(),
            body.y + offset as u16,
            1,
            "┃",
            ink.accent,
        );
    }
}

fn draw_labels(frame: &mut Frame, app: &App, view: &Viewer, line: Rect, ink: Ink, split: bool) {
    if view.searching || !view.query.is_empty() {
        search(frame, app, view, line, ink);
        return;
    }
    if let Status::Failed(reason) = view.status {
        print(
            frame,
            line.x,
            line.y,
            line.width,
            failure(app, reason),
            ink.bad,
        );
        return;
    }

    let old = app.t("Было", "Before");
    let new = app.t("Стало", "After");
    if split {
        let [left, right] = panes(line);
        frame.render_widget(Line::from(old).fg(ink.bad).bold().centered(), left);
        frame.render_widget(Line::from(new).fg(ink.good).bold().centered(), right);
        print(frame, left.right(), line.y, 1, "│", ink.border);
    } else {
        let labels = Line::from(vec![
            Span::styled(format!(" − {old}"), ink.bad),
            Span::styled(format!("    + {new}"), ink.good),
        ]);
        frame.render_widget(labels, line);
    }

    if view.horizontal > 0 {
        let offset = format!("→ {} ", number(view.horizontal));
        frame.render_widget(Line::from(offset).right_aligned().fg(ink.hot), line);
    }
}

fn search(frame: &mut Frame, app: &App, view: &Viewer, line: Rect, ink: Ink) {
    let count = view.match_count();
    let result = if view.query.is_empty() {
        app.t("Поиск", "Search").to_owned()
    } else if count == 0 {
        app.t("Нет совпадений", "No matches").to_owned()
    } else if let Some(index) = view.current_match() {
        format!("{} / {}", number(index + 1), number(count))
    } else {
        format!("{} {}", number(count), app.t("совп.", "hits"))
    };

    let width = line.width.saturating_sub(result.width() as u16 + 3);
    let cursor = if view.searching { "▏" } else { "" };
    let text = tail(&view.query, width.saturating_sub(3));

    print(
        frame,
        line.x + 1,
        line.y,
        width,
        format!("/ {text}{cursor}"),
        ink.hot,
    );
    frame.render_widget(Line::from(result).right_aligned().fg(ink.muted), line);
}

fn gutter_digits(patch: &Patch, rows: &[Row]) -> u16 {
    let mut largest = 0;
    for row in rows {
        let indices = match *row {
            Row::Full(source) => [Some(source), None],
            Row::Pair(left, right) => [left, right],
        };

        for source in indices.into_iter().flatten() {
            let line = &patch.lines[source];
            let line_number = line.old.max(line.new).unwrap_or_default();
            largest = largest.max(line_number);
        }
    }

    largest.to_string().len().clamp(2, 8) as u16
}

#[derive(Clone, Copy, PartialEq)]
enum Side {
    Both,
    Before,
    After,
}

struct Page<'a> {
    view: &'a Viewer,
    ink: Ink,
    digits: u16,
}

impl Page<'_> {
    fn draw_row(&self, frame: &mut Frame, line: Rect, row: Row) {
        match row {
            Row::Full(source) => self.cell(frame, line, source, Side::Both),
            Row::Pair(old, new) => {
                let [left, right] = panes(line);
                print(frame, left.right(), line.y, 1, "│", self.ink.border);

                if let Some(source) = old {
                    self.cell(frame, left, source, Side::Before);
                }
                if let Some(source) = new {
                    self.cell(frame, right, source, Side::After);
                }
            }
        }
    }

    fn line_style(&self, kind: Kind) -> Style {
        let ink = self.ink;
        match kind {
            Kind::Add => Style::new().fg(ink.good),
            Kind::Remove => Style::new().fg(ink.bad),
            Kind::File => Style::new().fg(ink.accent).bold(),
            Kind::Hunk => Style::new().fg(ink.heat).bold(),
            Kind::Meta => Style::new().fg(ink.muted),
            Kind::Context => Style::new().fg(ink.fg),
        }
    }

    fn gutter(&self, frame: &mut Frame, area: Rect, source: usize, side: Side) -> u16 {
        let line = &self.view.patch.lines[source];
        let style = if source == self.view.cursor {
            self.ink.label(true)
        } else {
            Style::new().fg(self.ink.muted)
        };

        let mut x = area.x + 1;
        for (column, value) in [(Side::Before, line.old), (Side::After, line.new)] {
            if side != Side::Both && column != side {
                continue;
            }

            if let Some(line_number) = value {
                let width = usize::from(self.digits);
                let label = format!("{line_number:>width$}");
                print(frame, x, area.y, self.digits, label, style);
            }
            x += self.digits + 1;
        }
        x
    }

    fn cell(&self, frame: &mut Frame, area: Rect, source: usize, side: Side) {
        let line = &self.view.patch.lines[source];
        let mut style = self.line_style(line.kind);
        if source == self.view.cursor {
            style = style.bold();
            print(frame, area.x, area.y, 1, "▸", self.ink.hot);
        }

        let query_bytes = self.view.query.len();
        let mut hit = self
            .view
            .match_offset(source)
            .map(|start| start..start + query_bytes);
        let emphasis = Style::new().fg(self.ink.hot).bold().underlined().reversed();

        let mut text = line.text.as_str();
        let mut x = area.x + 1;
        if matches!(line.kind, Kind::Context | Kind::Add | Kind::Remove) {
            let sign_x = self.gutter(frame, area, source, side);
            x = sign_x + 1;

            // Git can omit the leading space on otherwise empty context lines.
            if let Some(sign) = text.get(..1) {
                let matched = hit.as_ref().is_some_and(|range| range.start == 0);
                let sign_style = if matched { emphasis } else { style };
                print(frame, sign_x, area.y, 1, sign, sign_style);
                text = &text[1..];
                hit = hit.map(|range| range.start.saturating_sub(1)..range.end.saturating_sub(1));
            }
        }

        let width = area.right().saturating_sub(x);
        let body = Rect::new(x, area.y, width, 1);
        code(
            frame,
            body,
            text,
            self.view.horizontal,
            style,
            hit,
            emphasis,
        );
    }
}
