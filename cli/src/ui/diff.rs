use super::*;
use crate::git::patch::Failure;
use crate::patch::{Kind, Patch, Row};
use crate::viewer::{Status, Viewer};
use ratatui::widgets::Clear;

mod rows;

const HEADER_ROWS: u16 = 2;
const FOOTER_ROWS: u16 = 1;

pub(super) fn draw(frame: &mut Frame, app: &App, view: &Viewer, area: Rect, ink: Ink) {
    frame.render_widget(Clear, area);
    header(frame, app, view, area, ink);

    let split = view.split(area.width);
    let list = draw_panel(frame, app, view, area, ink, split);
    rows::draw(frame, app, view, list, ink, split);

    footer(frame, app, view, area, ink);
    if let Some(accept) = view.confirm {
        confirm(frame, app, area, ink, accept);
    }
}

fn draw_panel(
    frame: &mut Frame,
    app: &App,
    view: &Viewer,
    area: Rect,
    ink: Ink,
    split: bool,
) -> Rect {
    let patch = &view.patch;
    let total = patch.row_count(split);
    let current = if total == 0 {
        0
    } else {
        patch.row_for_line(split, view.cursor) + 1
    };
    let position = format!("{} / {}", number(current), number(total));

    let mode = if split {
        app.t("Сравнение", "Split")
    } else {
        app.t("Изменения", "Unified")
    };
    let title = if view.auto() && area.width >= 60 {
        format!("{mode} · {}", app.t("авто", "auto"))
    } else {
        mode.to_owned()
    };

    let height = area.height - HEADER_ROWS - FOOTER_ROWS;
    let outer = Rect::new(area.x, area.y + HEADER_ROWS, area.width, height);
    let title_width = usize::from(area.width).saturating_sub(position.width() + 10);
    let title = clip(&title, title_width);

    panel(frame, outer, ink, &title, true, &position)
}

fn failure(app: &App, reason: Failure) -> &'static str {
    match reason {
        Failure::Git => app.t(
            "Git не смог прочитать изменения",
            "Git could not read this diff",
        ),
        Failure::Missing => app.t("Нет локальных объектов Git", "Missing local Git objects"),
        Failure::Shallow => app.t(
            "Недоступно в неполном клоне",
            "Unavailable in shallow clone",
        ),
        Failure::AmbiguousPath => app.t("Путь к файлу неоднозначен", "Ambiguous file path"),
    }
}

fn line_unit(app: &App, count: usize) -> &'static str {
    let ru = match (count % 100, count % 10) {
        (11..=14, _) => "строк",
        (_, 1) => "строка",
        (_, 2..=4) => "строки",
        _ => "строк",
    };
    let en = if count == 1 { "line" } else { "lines" };

    app.t(ru, en)
}

fn status(app: &App, view: &Viewer, ink: Ink, compact: bool) -> (String, Color) {
    let count = view.patch.lines.len();
    let loaded = number(count);
    let lines = line_unit(app, count);

    match view.status {
        Status::Loading if view.resumed && !compact => {
            let label = app.t("Загрузка…", "Loading…");
            (format!("{label}   {loaded} {lines}"), ink.heat)
        }
        Status::Loading if view.resumed => {
            let label = app.t("Читаю…", "Loading…");
            (format!("{label} {loaded}"), ink.heat)
        }
        Status::Loading => (app.t("Загрузка…", "Loading…").to_owned(), ink.heat),
        Status::Paused if compact => (format!("{loaded}  [L] {}", app.t("Ещё", "More")), ink.hot),
        Status::Paused => {
            let limit = app.t("Лимит", "Limit");
            let action = app.t("Весь diff", "Full diff");
            (
                format!("{limit}   {loaded} {lines}   [L] {action}"),
                ink.hot,
            )
        }
        Status::Done => (app.t("Готово", "Loaded").to_owned(), ink.good),
        Status::Failed(_) => (app.t("Ошибка", "Failed").to_owned(), ink.bad),
        Status::Cancelled => (app.t("Прервано", "Stopped").to_owned(), ink.hot),
    }
}

fn header(frame: &mut Frame, app: &App, view: &Viewer, area: Rect, ink: Ink) {
    let top = Rect::new(area.x + 1, area.y, area.width - 2, 1);
    let file = Rect::new(top.x, top.y + 1, top.width, 1);

    let (state, color) = status(app, view, ink, area.width < 64);
    let short_oid: String = view.oid.chars().take(10).collect();
    let reserved = state.width() + short_oid.width() + 4;
    let repo = clip(&view.repo, usize::from(top.width).saturating_sub(reserved));

    let heading = Line::from(vec![
        Span::styled(repo, Style::new().fg(ink.fg).bold()),
        "  ".into(),
        Span::styled(clean(&short_oid), ink.accent),
    ]);
    let status_line = Line::from(state).right_aligned().fg(color).bold();

    frame.render_widget(heading, top);
    frame.render_widget(status_line, top);
    draw_file_name(frame, app, view, file, ink);
}

fn draw_file_name(frame: &mut Frame, app: &App, view: &Viewer, line: Rect, ink: Ink) {
    let patch = &view.patch;
    let current = patch.file_at(view.cursor);
    let filename = match (&view.file, current) {
        (Some(name), _) => name.as_str(),
        (None, Some(index)) => {
            let header = patch.files[index];
            diff_name(&patch.lines[header].text)
        }
        (None, None) => app.t("Все файлы", "All files"),
    };

    let index = current.map_or(0, |i| i + 1);
    let label = format!("{} {index}/{}", app.t("Файл", "File"), patch.files.len());
    let prefix = label.width() as u16 + 2;
    print(frame, line.x, line.y, line.width, label, ink.muted);

    let mut room = line.width.saturating_sub(prefix);
    if truncated_row(view, frame.area().width) {
        let marker = "[>8 KiB]";
        room = room.saturating_sub(marker.width() as u16 + 1);
        let warning = Line::from(marker).right_aligned().fg(ink.hot).bold();
        frame.render_widget(warning, line);
    }

    let text = tail(filename, room);
    let style = Style::new().fg(ink.fg).bold();
    print(frame, line.x + prefix, line.y, room, text, style);
}

fn truncated_row(view: &Viewer, width: u16) -> bool {
    let patch = &view.patch;
    if patch.lines.is_empty() {
        return false;
    }

    let split = view.split(width);
    let row = patch.row_for_line(split, view.cursor);
    let clipped = |i: usize| patch.lines[i].text.ends_with("[>8 KiB]");

    match patch.row(split, row) {
        Row::Full(source) => clipped(source),
        Row::Pair(a, b) => a.is_some_and(clipped) || b.is_some_and(clipped),
    }
}

fn diff_name(line: &str) -> &str {
    let names = line.strip_prefix("diff --git ").unwrap_or(line);

    // Keep an ambiguous or quoted Git header intact; a path can contain " b/".
    let Some(paths) = names.strip_prefix("a/") else {
        return names;
    };

    for (pos, _) in paths.match_indices(" b/") {
        if paths[..pos] == paths[pos + 3..] {
            return &paths[..pos];
        }
    }
    names
}

fn tail(text: &str, width: u16) -> String {
    let text = clean(text);
    let width = usize::from(width);
    if text.width() <= width {
        return text;
    }

    let graphemes = Span::raw(&text);
    let symbols = graphemes.styled_graphemes(Style::new()).collect::<Vec<_>>();
    let mut room = width.saturating_sub(1);
    let mut start = text.len();

    for symbol in symbols.iter().rev() {
        let Some(left) = room.checked_sub(symbol.symbol.width()) else {
            break;
        };
        room = left;
        start -= symbol.symbol.len();
    }

    format!("…{}", &text[start..])
}

fn panes(area: Rect) -> [Rect; 2] {
    let left_width = (area.width - 1) / 2;
    let right_width = area.width - left_width - 1;
    let right_x = area.x + left_width + 1;

    [
        Rect::new(area.x, area.y, left_width, 1),
        Rect::new(right_x, area.y, right_width, 1),
    ]
}

// Diff columns are terminal cells, not Unicode scalar values or bytes. Never
// split a combining sequence or move text left when clipping half a wide glyph.
fn code(
    frame: &mut Frame,
    area: Rect,
    text: &str,
    offset: usize,
    style: Style,
    hit: Option<std::ops::Range<usize>>,
    emphasis: Style,
) {
    const TAB_WIDTH: usize = 4;

    let end = offset.saturating_add(usize::from(area.width));
    let mut column = 0;
    let mut byte = 0;

    for part in text.split('\t') {
        let part = clean(part);
        for glyph in Span::raw(&part).styled_graphemes(style) {
            if column >= end {
                return;
            }

            let next_column = column + glyph.symbol.width();
            let next_byte = byte + glyph.symbol.len();
            let fits = column >= offset && next_column <= end && next_column != column;
            if fits {
                let matched = hit
                    .as_ref()
                    .is_some_and(|range| range.start < next_byte && range.end > byte);
                let color = if matched { emphasis } else { style };
                let x = area.x + (column - offset) as u16;
                frame
                    .buffer_mut()
                    .set_string(x, area.y, glyph.symbol, color);
            }

            byte = next_byte;
            column = next_column;
        }

        column += TAB_WIDTH - column % TAB_WIDTH;
        byte += 1;
    }
}

fn footer(frame: &mut Frame, app: &App, view: &Viewer, area: Rect, ink: Ink) {
    let line = Rect::new(area.x + 1, area.bottom() - 1, area.width - 2, 1);
    let cancel = ("Esc", app.t("Отмена", "Cancel"));

    if view.confirm.is_some() {
        let choices = [("←→", app.t("Выбор", "Select")), ("Enter", "OK"), cancel];
        chrome::keys(frame, line, ink, &choices);
        return;
    }

    if view.searching {
        let search = [("Enter", app.t("Найти", "Find")), cancel];
        chrome::keys(frame, line, ink, &search);
        return;
    }

    let exit = if view.resumed && view.loading() {
        ("Esc", app.t("Стоп", "Stop"))
    } else {
        ("Esc", app.t("Назад", "Back"))
    };

    let mut hints = vec![exit];
    if !view.query.is_empty() {
        hints.push(("N/⇧N", app.t("Совп.", "Matches")));
    }

    hints.extend([
        ("V", app.t("Вид", "View")),
        ("/", app.t("Поиск", "Search")),
        ("[ ]", app.t("Файл", "File")),
        ("↑↓", app.t("Строки", "Lines")),
        ("←→", app.t("Сдвиг", "Scroll")),
        ("PgUp/PgDn", app.t("Страница", "Page")),
    ]);
    chrome::keys(frame, line, ink, &hints);
}

fn confirm(frame: &mut Frame, app: &App, area: Rect, ink: Ink, accept: bool) {
    const DIALOG_HEIGHT: u16 = 7;
    const DIALOG_WIDTH: u16 = 56;

    let background = Rect {
        height: area.height - FOOTER_ROWS,
        ..area
    };
    dim_background(frame, background, ink);

    let width = area.width.min(DIALOG_WIDTH);
    let x = area.x + (area.width - width) / 2;
    let y = area.y + (area.height - DIALOG_HEIGHT) / 2;
    let outer = Rect::new(x, y, width, DIALOG_HEIGHT);
    frame.render_widget(Clear, outer);

    let title = app.t("Загрузить весь diff?", "Load the full diff?");
    let inner = panel(frame, outer, ink, title, true, "");

    let prompts = [
        app.t(
            "Будут прочитаны все изменения.",
            "This reads all remaining changes.",
        ),
        app.t(
            "Может потребоваться много памяти.",
            "This may use a lot of memory.",
        ),
    ];
    for (i, prompt) in prompts.into_iter().enumerate() {
        let line = Rect::new(inner.x, inner.y + i as u16, inner.width, 1);
        frame.render_widget(Line::from(prompt).centered().fg(ink.fg), line);
    }

    let buttons = Line::from(vec![
        Span::styled(app.t(" Отмена ", " Cancel "), ink.label(!accept)),
        "     ".into(),
        Span::styled(app.t(" Загрузить ", " Load "), ink.label(accept)),
    ])
    .centered();

    let actions = Rect::new(inner.x, inner.bottom() - 2, inner.width, 1);
    frame.render_widget(buttons, actions);
}

#[cfg(test)]
mod tests {
    use super::*;
    use ratatui::backend::TestBackend;

    #[test]
    fn scrolling_preserves_cells_and_highlights_a_whole_grapheme() {
        let mut terminal = Terminal::new(TestBackend::new(8, 1)).unwrap();

        let render = |frame: &mut Frame, offset| {
            code(
                frame,
                Rect::new(1, 0, 6, 1),
                "  風e\u{301}語xy",
                offset,
                Style::new(),
                Some(5..6),
                Style::new().underlined(),
            );
        };

        terminal.draw(|frame| render(frame, 0)).unwrap();
        let buffer = terminal.backend().buffer();
        assert_eq!(buffer[(3, 0)].symbol(), "風");
        assert_eq!(buffer[(6, 0)].symbol(), " ");
        assert_eq!(buffer[(7, 0)].symbol(), " ");

        terminal.draw(|frame| render(frame, 3)).unwrap();
        let buffer = terminal.backend().buffer();
        assert_eq!(buffer[(1, 0)].symbol(), " ");
        assert_eq!(buffer[(2, 0)].symbol(), "e\u{301}");
        assert!(buffer[(2, 0)].modifier.contains(Modifier::UNDERLINED));
        assert_eq!(buffer[(3, 0)].symbol(), "語");
        assert_eq!(buffer[(6, 0)].symbol(), "y");
    }

    #[test]
    fn filenames_can_contain_spaces_and_git_path_prefixes() {
        let line = "diff --git a/file b/文.rs b/file b/文.rs";
        assert_eq!(diff_name(line), "file b/文.rs");
        assert_eq!(tail(diff_name(line), 6), "…文.rs");
        assert_eq!(diff_name("diff --git a/old b/new"), "a/old b/new");
    }
}
