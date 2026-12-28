use super::*;
use crate::app::Metric;
use crate::menu::{Dialog, Edit, Page};
use ratatui::widgets::Clear;

pub(super) fn draw(frame: &mut Frame, app: &App, area: Rect, ink: Ink) {
    if area.width < 20 || area.height < 8 {
        return;
    }
    let Some(menu) = app.menus.last() else {
        return;
    };

    let rows = MenuRows::measure(app, menu);
    let step = wizard_step(app, &menu.page);
    let has_prompt = !menu.hint.is_empty() && app.input.is_none();
    let show_hint = app.searching() || menu.query.is_some() || has_prompt;

    // Filtering and editing can be active together. Keep both outside the list.
    let header_rows = u16::from(step.is_some()) + u16::from(show_hint);
    let input_rows = if app.input.is_some() { 2 } else { 0 };
    let layout = DialogLayout::fit(area, &menu.page, &rows, header_rows, input_rows);

    clear_background(frame, app, area, layout.outer);
    draw_border(frame, menu, layout.outer, ink, rows.choice_count);

    if let Some(current) = step {
        steps(frame, app, layout.header, ink, current);
    }
    if show_hint {
        draw_hint(frame, app, menu, layout.header, ink);
    }

    if rows.choice_count == 0 {
        let text = app.t("Совпадений нет", "No matches");
        let list = layout.list;
        print(frame, list.x, list.y, list.width, text, ink.muted);
    } else {
        choices(frame, app, menu, layout.list, ink, layout.first_row);
        scrollbar(frame, &layout, ink, rows.total_rows);
    }

    if let Some((kind, value)) = &app.input {
        draw_input(frame, app, layout.list, ink, *kind, value);
    }
}

// Settings headings take screen rows but are absent from keyboard navigation.
struct MenuRows {
    choice_count: usize,
    total_rows: usize,
    selected_row: usize,
}

impl MenuRows {
    fn measure(app: &App, menu: &Dialog) -> Self {
        let choice_count = menu.lines().count();
        let mut rows = Self {
            choice_count,
            total_rows: choice_count.max(1),
            selected_row: menu.selected,
        };
        if !matches!(menu.page, Page::Settings) {
            return rows;
        }

        for (index, (_, _, heading)) in menu.choices(app).enumerate() {
            if heading.is_none() {
                continue;
            }

            rows.total_rows += 1;
            if index <= menu.selected {
                rows.selected_row += 1;
            }
        }

        rows
    }
}

struct DialogLayout {
    outer: Rect,
    header: Rect,
    list: Rect,
    first_row: usize,
}

impl DialogLayout {
    fn fit(area: Rect, page: &Page, rows: &MenuRows, header_rows: u16, input_rows: u16) -> Self {
        const FRAME_ROWS: u16 = 2;
        let side_margin = if area.width >= 56 { 2 } else { 0 };
        let vertical_margin = if area.height >= 24 { 1 } else { 0 };
        let width = preferred_width(page).min(area.width - 2 * side_margin);
        let max_height = area.height - 2 * vertical_margin;

        let fixed_rows = FRAME_ROWS + header_rows + input_rows;
        let remaining = max_height - fixed_rows;
        let fits_with_padding = usize::from(remaining) >= rows.total_rows + 3;
        let room_for_gap = usize::from(remaining) > rows.total_rows || remaining > 10;
        let padding = u16::from(fits_with_padding);
        let header_gap = u16::from(header_rows > 0 && room_for_gap);

        let list_capacity = remaining - 2 * padding - header_gap;
        let visible = rows.total_rows.min(usize::from(list_capacity));
        let height = fixed_rows + 2 * padding + header_gap + visible as u16;
        let first_row = window(rows.selected_row, rows.total_rows, visible);

        let left = area.x + (area.width - width) / 2;
        let top = area.y + (area.height - height) / 2;
        let outer = Rect::new(left, top, width, height);
        let content = outer.inner(Margin::new(2, 1 + padding));
        let header = Rect {
            height: header_rows,
            ..content
        };
        let list = Rect::new(
            content.x,
            header.bottom() + header_gap,
            content.width,
            visible as u16,
        );

        Self {
            outer,
            header,
            list,
            first_row,
        }
    }
}

fn preferred_width(page: &Page) -> u16 {
    match page {
        Page::Period | Page::Palette | Page::Confirm(_) => 58,
        Page::Settings | Page::Help => 66,
        Page::Roots | Page::Profiles | Page::Profile(_) | Page::Authors => 78,
        Page::Commits(_) | Page::Commit(..) | Page::Analysis(_) => 110,
        _ => 94,
    }
}

fn clear_background(frame: &mut Frame, app: &App, area: Rect, outer: Rect) {
    let first_page = app.menus.first().map(|menu| &menu.page);
    if matches!(first_page, Some(Page::Roots)) {
        frame.render_widget(Clear, area);
        return;
    }

    let margin = Rect::new(
        outer.x.saturating_sub(1),
        outer.y.saturating_sub(1),
        outer.width + 2,
        outer.height + 2,
    );
    frame.render_widget(Clear, margin.intersection(area));
}

fn draw_border(frame: &mut Frame, menu: &Dialog, outer: Rect, ink: Ink, count: usize) {
    const TITLE_DECORATION_COLS: usize = 10;
    let current = number((menu.selected + 1).min(count));
    let counter = format!("{current} / {}", number(count));
    let reserved = TITLE_DECORATION_COLS + counter.width();
    let title_room = usize::from(outer.width).saturating_sub(reserved);
    let title = clip(&menu.title, title_room);

    panel(frame, outer, ink, &title, true, &counter);
}

fn draw_hint(frame: &mut Frame, app: &App, menu: &Dialog, header: Rect, ink: Ink) {
    let y = header.bottom() - 1;
    if app.searching() {
        let message = app.t("Ищу репозитории…", "Finding repositories…");
        print(frame, header.x, y, header.width, message, ink.hot);
        return;
    }

    if let Some(query) = &menu.query {
        let label = app.t("/ Поиск ", "/ Search ");
        let room = header.width.saturating_sub(label.width() as u16 + 1);
        let visible_query = tail(query, room);
        let cursor = if app.input.is_none() { "▏" } else { "" };
        let text = format!("{label}{visible_query}{cursor}");

        print(frame, header.x, y, header.width, text, ink.hot);
        return;
    }

    print(frame, header.x, y, header.width, &menu.hint, ink.muted);
}

fn draw_input(frame: &mut Frame, app: &App, list: Rect, ink: Ink, kind: Edit, value: &str) {
    let label_row = list.bottom();
    let label_style = Style::new().fg(ink.accent).bold();
    let label = app.edit_label(kind);
    print(frame, list.x, label_row, list.width, label, label_style);

    let input = tail(value, list.width - 3);
    let text = format!("› {input}▏");
    print(frame, list.x, label_row + 1, list.width, text, ink.hot);
}

fn scrollbar(frame: &mut Frame, layout: &DialogLayout, ink: Ink, total_rows: usize) {
    let visible = usize::from(layout.list.height);
    if total_rows <= visible {
        return;
    }

    let thumb_rows = (visible * visible / total_rows).max(1);
    let travel = visible - thumb_rows;
    let offset = layout.first_row * travel / (total_rows - visible);
    let x = layout.outer.right() - 1;

    for row in offset..offset + thumb_rows {
        print(frame, x, layout.list.y + row as u16, 1, "┃", ink.accent);
    }
}

fn wizard_step(app: &App, page: &Page) -> Option<usize> {
    let in_wizard = app
        .menus
        .iter()
        .any(|dialog| matches!(dialog.page, Page::Roots));
    if !in_wizard {
        return None;
    }

    match page {
        Page::Roots => Some(1),
        Page::Review => Some(2),
        Page::Profiles | Page::Profile(_) | Page::Keys(_) => Some(3),
        _ => None,
    }
}

fn steps(frame: &mut Frame, app: &App, area: Rect, ink: Ink, current: usize) {
    let labels = [
        app.t("Папки", "Folders"),
        app.t("Проекты", "Projects"),
        app.t("Профили", "Profiles"),
    ];
    let separator = if area.width >= 46 {
        "  ───  "
    } else {
        " › "
    };
    let mut x = area.x;

    for (index, label) in labels.iter().enumerate() {
        if index > 0 {
            let room = area.right().saturating_sub(x);
            print(frame, x, area.y, room, separator, ink.border);
            x += separator.width() as u16;
        }

        let step = index + 1;
        let prefix = if step < current {
            "✓".into()
        } else {
            step.to_string()
        };
        let text = format!("{prefix} {label}");
        let style = match step.cmp(&current) {
            std::cmp::Ordering::Less => Style::new().fg(ink.good),
            std::cmp::Ordering::Equal => Style::new().fg(ink.accent).bold().underlined(),
            std::cmp::Ordering::Greater => Style::new().fg(ink.muted),
        };

        let room = area.right().saturating_sub(x);
        print(frame, x, area.y, room, &text, style);
        x += text.width() as u16;
    }
}

enum MenuRow<'a> {
    Heading(&'static str),
    Choice(Choice<'a>),
}

struct Choice<'a> {
    index: usize,
    label: &'a str,
    current: bool,
}

fn visible_rows<'a>(menu: &'a Dialog, app: &'a App) -> impl Iterator<Item = MenuRow<'a>> {
    menu.choices(app)
        .enumerate()
        .flat_map(|(index, (label, current, heading))| {
            let entry = Choice {
                index,
                label,
                current,
            };
            let header = heading.map(MenuRow::Heading);
            [header, Some(MenuRow::Choice(entry))].into_iter().flatten()
        })
}

fn choices(frame: &mut Frame, app: &App, menu: &Dialog, list: Rect, ink: Ink, start: usize) {
    let rows = visible_rows(menu, app)
        .skip(start)
        .take(usize::from(list.height));
    for (offset, row) in rows.enumerate() {
        let area = Rect::new(list.x, list.y + offset as u16, list.width, 1);
        match row {
            MenuRow::Heading(title) => {
                let rule = "─".repeat(usize::from(area.width));
                let style = Style::new().fg(ink.accent).bold();
                print(frame, area.x, area.y, area.width, rule, ink.border);
                print(
                    frame,
                    area.x,
                    area.y,
                    area.width,
                    format!("{title}  "),
                    style,
                );
            }
            MenuRow::Choice(choice) => draw_choice(frame, app, menu, area, ink, choice),
        }
    }
}

fn draw_choice(
    frame: &mut Frame,
    app: &App,
    menu: &Dialog,
    row: Rect,
    ink: Ink,
    choice: Choice<'_>,
) {
    let focused = choice.index == menu.selected && app.input.is_none() && !app.searching();
    let destructive =
        matches!(menu.page, Page::Confirm(_)) && choice.index == 1 && menu.query.is_none();
    let style = if destructive {
        ink.label(focused).fg(ink.bad)
    } else if choice.current && !focused {
        Style::new().fg(ink.good).bold()
    } else {
        ink.label(focused)
    };

    if focused {
        frame.buffer_mut().set_style(row, style);
        print(frame, row.x, row.y, 2, "›", style);
    }
    if choice.current {
        print(frame, row.x + 2, row.y, 2, "✓", style);
    }

    let marker_cols = match menu.page {
        Page::Period | Page::Scopes | Page::Authors | Page::Palette => 4,
        _ => 2,
    };
    let field = Rect::new(row.x + marker_cols, row.y, row.width - marker_cols, 1);
    let label = choice.label;

    match &menu.page {
        Page::Palette => palette_choice(frame, field, app.settings.theme, choice, focused),
        Page::Settings => {
            let value_style = if focused { style } else { style.fg(ink.muted) };
            setting_choice(frame, field, label, style, value_style);
        }
        page if needs_path_preview(page, label, field.width) => {
            let preview = path_preview(label, field.width);
            print(frame, field.x, field.y, field.width, preview, style);
        }
        _ => print(frame, field.x, field.y, field.width, label, style),
    }
}

fn palette_choice(frame: &mut Frame, field: Rect, theme: Theme, choice: Choice<'_>, focused: bool) {
    let palette = Palette::ALL[choice.index];
    let sample = Ink::new(theme, palette);
    let name_style = sample.label(focused);
    print(frame, field.x, field.y, 10, choice.label, name_style);

    let width = palette::SAMPLE_WIDTH;
    let swatch = Rect::new(field.right() - width, field.y, width, 1);
    frame.render_widget(Clear, swatch);
    palette::sample(frame, swatch, sample);
}

fn setting_choice(frame: &mut Frame, field: Rect, label: &str, style: Style, value_style: Style) {
    let Some((key, value)) = label.split_once("   ") else {
        print(frame, field.x, field.y, field.width, label, style);
        return;
    };

    let room = field.width.saturating_sub(key.width() as u16 + 1);
    let value_cols = room.min(value.width() as u16);
    let value_x = field.right() - value_cols;

    print(frame, field.x, field.y, field.width, key, style);
    print(frame, value_x, field.y, value_cols, value, value_style);
}

fn needs_path_preview(page: &Page, label: &str, width: u16) -> bool {
    let shows_paths = matches!(
        page,
        Page::Roots
            | Page::Review
            | Page::Scopes
            | Page::Coverage
            | Page::Project(_)
            | Page::Event(_)
            | Page::Commit(..)
            | Page::Analysis(Metric::Files)
    );

    shows_paths && label.contains(['/', '\\']) && label.width() > usize::from(width)
}

fn path_preview(label: &str, width: u16) -> String {
    // Retain both the kind of entry and the repository/file name.
    let prefix = clip(label, usize::from(width) / 3);
    let prefix = prefix.strip_suffix('…').unwrap_or(&prefix);
    let suffix = tail(label, width - prefix.width() as u16);

    format!("{prefix}{suffix}")
}

// Keep the cursor and the most recently typed characters visible.
fn tail(value: &str, width: u16) -> String {
    let value = clean(value);
    if value.width() <= width as usize {
        return value;
    }

    let mut left = width.saturating_sub(1) as usize;
    let mut start = value.len();
    for (i, ch) in value.char_indices().rev() {
        let Some(rest) = left.checked_sub(ch.width().unwrap_or(0)) else {
            break;
        };
        left = rest;
        start = i;
    }

    format!("…{}", &value[start..])
}

#[cfg(test)]
mod tests {
    use super::*;
    use ratatui::backend::TestBackend;

    fn render(app: &App, width: u16, height: u16) -> String {
        let ink = Ink::new(Theme::Mono, Palette::Ocean);
        let backend = TestBackend::new(width, height);
        let mut term = Terminal::new(backend).unwrap();
        term.draw(|frame| {
            let area = frame.area();
            draw(frame, app, area, ink);
        })
        .unwrap();

        let buffer = term.backend().buffer();
        let rows = buffer.content.chunks_exact(usize::from(width));
        let text: Vec<String> = rows
            .map(|row| row.iter().map(|cell| cell.symbol()).collect())
            .collect();

        text.join("\n")
    }

    #[test]
    fn compact_wizard_keeps_search_and_input_separate() {
        let mut app = App::isolated();
        app.settings.english = true;
        app.menus.clear();
        app.open(Page::Roots);

        let long_path = format!("{}\x1b[2J箱", "long/".repeat(12));
        app.menus.last_mut().unwrap().query = Some("Add".into());
        app.input = Some((Edit::Root, long_path));

        let screen = render(&app, 40, 10);
        let labels = [
            "1 Folders",
            "2 Projects",
            "3 Profiles",
            "/ Search Add",
            "Add folder",
            "Folder path",
            "箱",
            "▏",
        ];
        for label in labels {
            assert!(screen.contains(label), "{screen}");
        }
        assert!(!screen.contains('\x1b'));
    }

    #[test]
    fn settings_headings_do_not_take_selection_or_search_positions() {
        let mut app = App::isolated();
        app.menus.clear();
        app.open(Page::Settings);

        let all = render(&app, 80, 24);
        let headings = ["Источники", "Профили", "Интерфейс", "Данные"];
        for heading in headings {
            assert!(all.contains(heading), "{all}");
        }

        app.menus.last_mut().unwrap().query = Some("Режим терминала".into());
        let filtered = render(&app, 40, 10);
        for label in ["1 / 1", "Интерфейс", "› Режим терминала"] {
            assert!(filtered.contains(label), "{filtered}");
        }
        assert!(!filtered.contains("Источники"));
    }
}
