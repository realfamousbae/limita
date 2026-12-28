mod content;
mod digits;

use ratatui::widgets::Clear;

use super::*;
use content::Chapter;
use digits::Digits;

const REVEAL_MS: u128 = 230;

pub(super) fn draw(frame: &mut Frame, app: &App, area: Rect, ink: Ink) {
    let Some(index) = app.story else {
        return;
    };
    if !fits(area) || app.report.rows.is_empty() {
        return;
    }

    frame.render_widget(Clear, area);
    let bounds = story_bounds(area);
    let Some(chapter) = Chapter::for_slide(app, index, usize::from(bounds.width)) else {
        return;
    };

    let colors = [ink.accent, ink.good, ink.hot, ink.heat];
    let accent = colors[index % colors.len()];
    let pages = app.story_pages();
    header(frame, app, bounds, ink, index, pages);
    progress(frame, bounds, ink, accent, index, pages);
    footer(frame, app, bounds, ink, index == pages - 1);

    let elapsed_ms = if app.animating() {
        app.reveal.elapsed().as_millis().min(REVEAL_MS)
    } else {
        REVEAL_MS
    };
    draw_chapter(frame, bounds, ink, accent, chapter, elapsed_ms);
}

fn story_bounds(area: Rect) -> Rect {
    let horizontal = (area.width / 32).clamp(1, 5);
    let vertical = (area.height / 25).min(2);
    area.inner(Margin::new(horizontal, vertical))
}

struct SlideLayout {
    heading: u16,
    number: Rect,
    unit: u16,
    detail: u16,
}

impl SlideLayout {
    const HEADER_ROWS: u16 = 2;
    const TEXT_ROWS: u16 = 4;
    const FOOTER_ROWS: u16 = 1;
    const FIXED_ROWS: u16 = Self::HEADER_ROWS + Self::TEXT_ROWS + Self::FOOTER_ROWS;

    fn measure(area: Rect, digit_rows: u16) -> Self {
        let spare = area.height - Self::FIXED_ROWS - digit_rows;
        let number_gap = (spare / 4).min(3);
        let detail_gap = spare.div_ceil(6).min(3);

        let free_rows = spare - 2 * number_gap - detail_gap;
        let heading = area.y + Self::HEADER_ROWS + free_rows / 2;
        let number_y = heading + 1 + number_gap;

        let number = Rect::new(area.x, number_y, area.width, digit_rows);
        let unit = number.bottom() + number_gap;
        let detail = unit + 1 + detail_gap;

        Self {
            heading,
            number,
            unit,
            detail,
        }
    }
}

fn draw_chapter(
    frame: &mut Frame,
    area: Rect,
    ink: Ink,
    accent: Color,
    chapter: Chapter,
    elapsed_ms: u128,
) {
    let available_rows = area.height - SlideLayout::FIXED_ROWS;
    let digits = Digits::fit(&chapter.number, area.width, available_rows);
    let layout = SlideLayout::measure(area, digits.height);
    digits.draw(frame, layout.number, accent, elapsed_ms);

    let body = Style::new().fg(ink.fg);
    let unit = Style::new().fg(accent).bold();
    let note = Style::new().fg(ink.muted);
    let lines = [
        (layout.heading, chapter.heading, body.bold()),
        (layout.unit, chapter.unit.as_str(), unit),
        (layout.detail, chapter.detail.as_str(), body),
        (layout.detail + 1, chapter.note.as_str(), note),
    ];

    for (y, text, style) in lines {
        let clipped = clip(text, usize::from(area.width));
        let row = Rect::new(area.x, y, area.width, 1);
        frame.render_widget(Line::styled(clipped, style).centered(), row);
    }
}

fn header(frame: &mut Frame, app: &App, area: Rect, ink: Ink, index: usize, pages: usize) {
    let title = match app.filter.period.span() {
        Some(span) => date_range(span),
        None => app.t("Всё время", "All time").to_owned(),
    };
    let brand = "●─╮ lcommit-recap";
    let counter = format!("{} / {pages}", index + 1);

    let header = Rect::new(area.x, area.y, area.width, 1);
    let width = usize::from(area.width);
    let space_for_brand = width >= 2 * (brand.width() + 2) + title.width();
    if space_for_brand {
        frame.render_widget(Line::from(brand).fg(ink.accent).bold(), header);
        frame.render_widget(Line::from(title).centered().fg(ink.muted), header);
    } else {
        let shortened = clip(&title, width - counter.width() - 2);
        frame.render_widget(Line::from(shortened).fg(ink.muted), header);
    }

    let position = Line::from(counter).right_aligned().bold().fg(ink.fg);
    frame.render_widget(position, header);
}

fn progress(frame: &mut Frame, area: Rect, ink: Ink, accent: Color, selected: usize, pages: usize) {
    let width = usize::from(area.width);
    let edge = |slide: usize| (width + 1) * slide / pages;

    for index in 0..pages {
        let x = edge(index);
        let length = edge(index + 1) - x - 1;
        let segment = Rect::new(area.x + x as u16, area.y + 1, length as u16, 1);

        // Different glyphs keep progress readable without terminal colors.
        let (glyph, tint) = match index.cmp(&selected) {
            std::cmp::Ordering::Less => ("━", ink.good),
            std::cmp::Ordering::Equal => ("█", accent),
            std::cmp::Ordering::Greater => ("─", ink.border),
        };

        frame.render_widget(Line::from(glyph.repeat(length)).fg(tint), segment);
    }
}

fn footer(frame: &mut Frame, app: &App, area: Rect, ink: Ink, last: bool) {
    let next = if last {
        app.t(" Готово", " Finish")
    } else {
        app.t(" Далее", " Next")
    };

    let (browse, spacing) = if area.width >= 52 {
        (app.t(" Листать", " Browse"), "    ")
    } else {
        ("", " ")
    };

    let key = |s: &'static str| Span::styled(s, Style::new().fg(ink.accent).bold());
    let keys = vec![
        key("[←]"),
        " ".into(),
        key("[→]"),
        browse.into(),
        spacing.into(),
        key("[Space]"),
        next.into(),
        spacing.into(),
        key("[Esc]"),
        app.t(" Итоги", " Recap").into(),
    ];

    let row = Rect::new(area.x, area.bottom() - 1, area.width, 1);
    frame.render_widget(Line::from(keys).fg(ink.muted).centered(), row);
}

fn date_range(span: crate::model::Span) -> String {
    if span.start == span.end {
        return span.start.to_string();
    }

    format!("{} – {}", span.start, span.end)
}
