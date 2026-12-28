mod activity;
mod charts;
mod chrome;
mod dialog;
mod diff;
mod explore;
mod palette;
mod story;
mod updates;

use ratatui::prelude::*;
use unicode_width::{UnicodeWidthChar, UnicodeWidthStr};

use crate::app::{App, Author, Focus};
use crate::menu::choices::short_path;
use crate::model::{Palette, Period, Scope, Theme};

const MIN_WIDTH: u16 = 40;
const MIN_HEIGHT: u16 = 12;

#[derive(Clone, Copy)]
struct Ink {
    fg: Color,
    muted: Color,
    accent: Color,
    good: Color,
    hot: Color,
    bad: Color,
    border: Color,
    heat: Color,
    levels: [Color; 4],
}

impl Ink {
    fn label(self, selected: bool) -> Style {
        if selected {
            Style::new().fg(self.accent).bold().reversed()
        } else {
            Style::new().fg(self.fg)
        }
    }
}

fn clean(text: &str) -> String {
    let printable = |character: char| {
        let bidi_control = matches!(character, '\u{202a}'..='\u{202e}' | '\u{2066}'..='\u{2069}');
        if character.is_control() || bidi_control {
            return '�';
        }

        character
    };

    text.chars().map(printable).collect()
}

fn clip(text: &str, width: usize) -> String {
    if width == 0 {
        return String::new();
    }

    let mut line = clean(text);
    if line.width() <= width {
        return line;
    }

    let mut used = 0;
    for (offset, c) in line.char_indices() {
        used += c.width().unwrap_or_default();
        if used >= width {
            line.truncate(offset);
            break;
        }
    }

    line.push('…');
    line
}

fn print(
    frame: &mut Frame,
    x: u16,
    y: u16,
    width: u16,
    text: impl AsRef<str>,
    style: impl Into<Style>,
) {
    if x >= frame.area().right() || y >= frame.area().bottom() || width == 0 {
        return;
    }

    let columns = usize::from(width);
    let visible = clip(text.as_ref(), columns);
    frame
        .buffer_mut()
        .set_stringn(x, y, visible, columns, style);
}

pub(crate) fn number(value: impl std::fmt::Display) -> String {
    let value = value.to_string();
    let mut grouped = String::new();
    let mut follows_digit = false;

    for (offset, character) in value.char_indices() {
        let remaining = value.len() - offset;
        if follows_digit && remaining.is_multiple_of(3) {
            grouped.push(' ');
        }
        grouped.push(character);
        follows_digit = character.is_ascii_digit();
    }

    grouped
}

fn bar(value: usize, peak: usize, width: usize) -> String {
    const FRACTIONS: [char; 8] = [' ', '▏', '▎', '▍', '▌', '▋', '▊', '▉'];

    if value == 0 || peak == 0 || width == 0 {
        return String::new();
    }

    let units = width as u128 * FRACTIONS.len() as u128;
    let filled = (value.min(peak) as u128 * units).div_ceil(peak as u128) as usize;
    let remainder = filled % FRACTIONS.len();

    let mut blocks = "█".repeat(filled / FRACTIONS.len());
    if remainder > 0 {
        blocks.push(FRACTIONS[remainder]);
    }

    blocks
}

fn window(selected: usize, total: usize, visible: usize) -> usize {
    selected
        .saturating_sub(visible / 2)
        .min(total.saturating_sub(visible))
}

fn panel(frame: &mut Frame, area: Rect, ink: Ink, title: &str, active: bool, right: &str) -> Rect {
    use ratatui::widgets::{Block, BorderType};

    let border = if active { ink.accent } else { ink.border };
    let style = if active {
        Style::new().fg(ink.accent).bold()
    } else {
        Style::new().fg(ink.fg)
    };

    let mark = if active { "◆ " } else { "" };
    let title_width = usize::from(area.width.saturating_sub(4));
    let label = clip(&format!(" {mark}{title} "), title_width);
    let remaining = usize::from(area.width).saturating_sub(label.width() + 6);

    let mut block = Block::bordered()
        .border_type(BorderType::Rounded)
        .border_style(Style::new().fg(border))
        .title_top(Line::styled(label, style));
    if !right.is_empty() && remaining >= right.width() {
        let text = format!(" {} ", clean(right));
        let hint = Line::from(text).fg(ink.muted).right_aligned();
        block = block.title_top(hint);
    }

    let inner = block.inner(area);
    frame.render_widget(block, area);
    inner
}

pub fn fits(area: Rect) -> bool {
    area.width >= MIN_WIDTH && area.height >= MIN_HEIGHT
}

pub fn draw(frame: &mut Frame, app: &App) {
    let full = frame.area();
    let ink = Ink::new(app.settings.theme, app.visible_palette());

    if !fits(full) {
        let prompt = if full.width < 28 {
            "40×12"
        } else {
            app.t("Увеличьте окно до 40×12", "Resize to at least 40×12")
        };
        print(frame, 0, full.height / 2, full.width, prompt, ink.hot);
        return;
    }

    if let Some(view) = &app.viewer {
        diff::draw(frame, app, view, full, ink);
        return;
    }
    if app.story.is_some() {
        story::draw(frame, app, full, ink);
        return;
    }

    draw_workspace(frame, app, full, ink);
    if let Some(panel) = app.updater.panel {
        updates::draw(frame, app, full, ink, panel);
    }
}

fn draw_workspace(frame: &mut Frame, app: &App, full: Rect, ink: Ink) {
    let expanded = full.height >= 30 && full.width >= 80;
    let header_rows = if expanded { 5 } else { 3 };
    let [top, content, foot] = Layout::vertical([
        Constraint::Length(header_rows),
        Constraint::Fill(1),
        Constraint::Length(1),
    ])
    .areas(full);

    let wizard = matches!(
        app.menus.first().map(|m| &m.page),
        Some(crate::menu::Page::Roots)
    );
    chrome::header(frame, app, top, ink, wizard);
    match (wizard, app.tab) {
        (true, _) => {}
        (false, 0) => charts::draw(frame, app, content, ink),
        (false, _) => explore::draw(frame, app, content, ink),
    }

    if !app.menus.is_empty() {
        let backdrop = full.inner(Margin::new(0, 1));
        dim_background(frame, backdrop, ink);
        dialog::draw(frame, app, backdrop, ink);
    }

    chrome::footer(frame, app, foot, ink);
}

fn dim_background(frame: &mut Frame, area: Rect, ink: Ink) {
    let emphasis = Modifier::REVERSED | Modifier::BOLD | Modifier::UNDERLINED;
    let dim = Style::new().fg(ink.muted).dim().remove_modifier(emphasis);
    frame.buffer_mut().set_style(area, dim);
}

#[cfg(test)]
mod tests;
