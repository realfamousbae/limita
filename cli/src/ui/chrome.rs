use super::*;
use crate::menu::{Dialog, Page};

type Hint = (&'static str, &'static str);

// Drop whole hints on narrow terminals so a key never loses its description.
pub(super) fn keys(frame: &mut Frame, line: Rect, ink: Ink, labels: &[(&str, &str)]) {
    let gap_cols = match line.width {
        100.. => 3,
        62.. => 2,
        _ => 1,
    };
    let key_style = Style::new().fg(ink.accent).bold();
    let mut x = line.x;

    for &(key, action) in labels {
        let cap = match key {
            "[ ]" => key.to_owned(),
            _ => format!("[{key}]"),
        };

        let label = if action.is_empty() {
            String::new()
        } else {
            format!(" {action}")
        };

        let cap_cols = cap.width() as u16;
        let action_cols = label.width() as u16;
        let hint_cols = cap_cols + action_cols;
        if hint_cols > line.right().saturating_sub(x) {
            continue;
        }

        print(frame, x, line.y, cap_cols, cap, key_style);
        print(frame, x + cap_cols, line.y, action_cols, label, ink.muted);
        x += hint_cols + gap_cols;
    }
}

pub(super) fn header(frame: &mut Frame, app: &App, area: Rect, ink: Ink, wizard: bool) {
    let side_margin = if area.width >= 100 { 2 } else { 1 };
    let inner = area.inner(Margin::new(side_margin, 0));
    let title = Rect::new(inner.x, inner.y, inner.width, 1);

    title_line(frame, app, title, ink, wizard);
    if wizard {
        return;
    }

    let middle = inner.y + inner.height / 2;
    let tabs_row = Rect::new(inner.x, middle, inner.width, 1);
    let filter_row = Rect::new(inner.x, inner.bottom() - 1, inner.width, 1);

    tabs(frame, app, tabs_row, ink);
    filters(frame, app, filter_row, ink);
}

fn title_line(frame: &mut Frame, app: &App, row: Rect, ink: Ink, wizard: bool) {
    let brand = if row.width >= 56 {
        "●─╮ lcommit-recap"
    } else {
        "lcommit-recap"
    };
    let brand_cols = brand.width() as u16;
    let brand_style = Style::new().fg(ink.fg).bold();
    print(frame, row.x, row.y, brand_cols, brand, brand_style);

    let partial = app.data.iter().filter(|snapshot| snapshot.partial).count();
    let issues = partial + app.progress.failed.len() + app.progress.unreadable;
    let status = status_message(app, row.width, wizard, issues);
    let language = app.t("RU", "EN");
    let status_room = usize::from(row.width - brand_cols - 1);
    let status = clip(&format!("{status}  {language}"), status_room);

    let status_cols = status.width() as u16;
    let status_x = row.right() - status_cols;
    let warning = issues > 0 || app.vault.is_none();
    let color = if warning { ink.hot } else { ink.muted };
    print(frame, status_x, row.y, status_cols, status, color);

    let start = row.x + brand_cols + 1;
    let room = status_x.saturating_sub(start + 1);
    let shortcuts = Rect::new(start, row.y, room, 1);

    let show_badge = !wizard && app.updater.badge(&app.settings.updates);
    title_shortcuts(frame, app, shortcuts, ink, show_badge);
}

fn status_message(app: &App, width: u16, wizard: bool, issues: usize) -> String {
    if app.searching() {
        return app.t("Поиск…", "Searching…").into();
    }

    if app.active() {
        let scanning = app.t("Сканирую", "Scanning");
        let progress = &app.progress;
        return format!("{scanning} {}/{}", progress.done, progress.total);
    }

    let compact = width < 60;
    if issues > 0 && !wizard {
        let label = if compact {
            app.t("Ошибки", "Issues")
        } else {
            app.t("Неполные данные", "Incomplete")
        };
        return format!("[I] {label} {issues}");
    }

    if app.vault.is_none() {
        return app.t("Только в памяти", "Memory only").into();
    }

    if compact {
        return "SQLCipher".into();
    }

    app.t("Локально   SQLCipher", "Local   SQLCipher").into()
}

fn title_shortcuts(frame: &mut Frame, app: &App, area: Rect, ink: Ink, show_badge: bool) {
    let mut x = area.x;
    if show_badge {
        let badge = super::updates::badge(app, usize::from(area.width));
        let badge_cols = badge.width() as u16;
        if badge_cols > 0 {
            print(frame, x, area.y, badge_cols, badge, ink.label(true));
            x += badge_cols + 1;
        }
    }

    x += 1;
    if !app.menus.is_empty() || x >= area.right() {
        return;
    }

    let mut shortcuts = vec![
        ("Space", app.t("Истории", "Stories")),
        ("S", app.t("Настройки", "Settings")),
        ("R", app.t("Сканировать", "Rescan")),
    ];
    if !show_badge && !app.updater.offline {
        shortcuts.push(("U", app.t("Обновления", "Updates")));
    }
    shortcuts.push(("I", app.t("Источники", "Sources")));

    let remaining = Rect::new(x, area.y, area.right() - x, 1);
    keys(frame, remaining, ink, &shortcuts);
}

fn tab_labels(app: &App, width: u16) -> [&'static str; 4] {
    match (app.settings.english, width) {
        (false, 0..=50) => ["Итог", "Репо", "Анализ", "Здесь"],
        (true, 0..=50) => ["Recap", "Repos", "Stats", "Local"],
        (false, 51..=70) => ["Итоги", "Проекты", "Аналитика", "Устройство"],
        (true, 51..=70) => ["Recap", "Projects", "Analysis", "Device"],
        (false, _) => ["Итоги", "Проекты", "Аналитика", "На этом устройстве"],
        (true, _) => ["Recap", "Projects", "Analysis", "On this device"],
    }
}

fn tabs(frame: &mut Frame, app: &App, row: Rect, ink: Ink) {
    let labels = tab_labels(app, row.width);
    let separator = if row.width <= 50 { "" } else { " " };
    let prefix_cols = "[1]".len() + separator.len();
    let total_cols: usize = labels.iter().map(|name| prefix_cols + name.width()).sum();
    let spare = usize::from(row.width).saturating_sub(total_cols);
    let gap_cols = (spare / (labels.len() - 1)).clamp(1, 7) as u16;

    let mut x = row.x;
    for (index, label) in labels.iter().enumerate() {
        let style = if app.tab != index {
            Style::new().fg(ink.muted)
        } else if app.focus == Focus::Page {
            ink.label(true)
        } else {
            Style::new().fg(ink.accent).bold().underlined()
        };

        let name = format!("[{}]{separator}{label}", index + 1);
        let width = name.width() as u16;
        print(frame, x, row.y, width, name, style);
        x += width + gap_cols;
    }
}

fn period_label(app: &App, compact: bool) -> String {
    let period = match app.filter.period {
        Period::Day(day) => {
            let format = if compact { "%d.%m" } else { "%F" };
            day.strftime(format).to_string()
        }
        Period::Week(_) | Period::Custom(_) => {
            let span = app.bounds();
            if compact {
                let first = span.start.strftime("%d.%m");
                let last = span.end.strftime("%d.%m");
                format!("{first}–{last}")
            } else {
                format!("{}…{}", span.start, span.end)
            }
        }
        Period::Month(day) => day.strftime("%Y-%m").to_string(),
        Period::Quarter(day) => {
            let quarter = (day.month() - 1) / 3 + 1;
            format!("Q{quarter} {}", day.year())
        }
        Period::Year(day) => day.year().to_string(),
        Period::All if compact => app.t("Всё", "All").into(),
        Period::All => app.t("Всё время", "All time").into(),
    };

    if compact {
        return period;
    }

    format!("‹ {period} ›")
}

fn scope_label(app: &App, compact: bool) -> String {
    match &app.filter.scope {
        Scope::All if compact => app.t("Все", "All").into(),
        Scope::All => app.t("Все репозитории", "All repositories").into(),
        Scope::Folder(path) if compact => {
            let name = path.file_name().unwrap_or(path.as_os_str());
            name.to_string_lossy().into_owned()
        }
        Scope::Folder(path) => short_path(path),
        Scope::Repo(common) => {
            let index = app.data.iter().position(|s| s.repo.common == *common);
            index.map_or_else(|| "—".into(), |i| app.project(i))
        }
    }
}

fn author_label(app: &App, compact: bool) -> String {
    match &app.author {
        Author::Mine if compact => app.t("Мои", "Mine").into(),
        Author::Mine => app.t("Мои профили", "My profiles").into(),
        Author::All if compact => app.t("Все", "All").into(),
        Author::All => app.t("Все авторы", "All authors").into(),
        Author::Email(email) => email.clone(),
        Author::Profile(index) => {
            let profile = app.settings.profiles.get(*index);
            profile.map(|p| p.name.clone()).unwrap_or_default()
        }
    }
}

fn filters(frame: &mut Frame, app: &App, row: Rect, ink: Ink) {
    const KEY_AND_GAPS: u16 = 5; // "[P] " and a trailing space.
    const MIN_SCOPE_AND_AUTHOR: u16 = 19;

    let compact = row.width < 63;
    let period = period_label(app, compact);
    let scope = scope_label(app, compact);
    let author = author_label(app, compact);

    let period_cols = (period.width() as u16 + KEY_AND_GAPS)
        .max(row.width / 4)
        .min(row.width - MIN_SCOPE_AND_AUTHOR);
    let remaining = row.width - period_cols;
    let scope_cols = remaining / 2;

    let fields = [
        (period_cols, Focus::Period, "[P]", period),
        (scope_cols, Focus::Scope, "[F]", scope),
        (remaining - scope_cols, Focus::Author, "[A]", author),
    ];
    let key_style = Style::new().fg(ink.accent).bold();
    let mut x = row.x;

    for (width, focus, key, label) in fields {
        if app.focus == focus {
            let text = format!("{key} {label}");
            print(frame, x, row.y, width - 1, text, ink.label(true));
        } else {
            print(frame, x, row.y, 3, key, key_style);
            print(frame, x + 4, row.y, width - KEY_AND_GAPS, label, ink.fg);
        }
        x += width;
    }
}

pub(super) fn footer(frame: &mut Frame, app: &App, area: Rect, ink: Ink) {
    let row = area.inner(Margin::new(1, 0));
    if let Some(notice) = app.notice {
        print(frame, row.x, row.y, row.width, notice, ink.hot);
        return;
    }

    let hints = if app.searching() {
        vec![("Esc", app.t("Прервать поиск", "Stop discovery"))]
    } else if app.input.is_some() {
        vec![
            ("Enter", app.t("Принять", "Accept")),
            ("Esc", app.t("Отмена", "Cancel")),
        ]
    } else if let Some(menu) = app.menus.last() {
        menu_hints(app, menu)
    } else {
        dashboard_hints(app, row.width)
    };

    keys(frame, row, ink, &hints);
}

fn menu_hints(app: &App, menu: &Dialog) -> Vec<Hint> {
    let t = |a, b| app.t(a, b);
    let searching = menu.query.is_some();
    let escape = if searching {
        ("Esc", t("Закрыть поиск", "End search"))
    } else if app.menus.len() == 1 && matches!(menu.page, Page::Roots) {
        ("Esc", t("Выход", "Quit"))
    } else {
        ("Esc", t("Назад", "Back"))
    };

    let enter = ("Enter", t("Выбрать", "Select"));
    let select = ("↑↓", t("Выбор", "Select"));
    let search = ("/", t("Поиск", "Search"));

    match menu.page {
        Page::Help => vec![select, escape, search],
        Page::Palette => vec![
            enter,
            ("Esc", t("Отмена", "Cancel")),
            ("↑↓", t("Пример", "Preview")),
        ],
        Page::Settings | Page::Roots if !searching => {
            vec![enter, escape, ("L", "RU/EN"), select, search]
        }
        Page::Commits(..) if !searching => vec![enter, ("D", "Diff"), escape, search, select],
        Page::Commit(..) => {
            let mut hints = Vec::new();
            if !searching {
                hints.push(("D", t("Весь diff", "Full diff")));
            }
            hints.extend([("Enter", t("Файл", "File")), escape, search, select]);
            hints
        }
        _ => vec![enter, escape, search, select],
    }
}

fn dashboard_hints(app: &App, width: u16) -> Vec<Hint> {
    let t = |a, b| app.t(a, b);
    let calendar = app.tab == 0 && app.focus == Focus::Content && !app.report.rows.is_empty();
    let by_week = if calendar {
        let span = app.bounds();
        span.start != span.end
    } else {
        false
    };

    let (movement, action) = focus_hints(app, by_week);
    let mut hints = vec![("Tab", t("Блок", "Panel")), ("Enter", action)];
    if width >= 50 {
        hints.push(movement);
    }

    if width < 60 {
        hints.extend([("?", ""), ("Q", "")]);
        return hints;
    }

    if by_week {
        hints.push(("←→", t("Неделя", "Week")));
    }
    hints.extend([
        ("?", t("Помощь", "Help")),
        ("Q", t("Выход", "Quit")),
        ("C", t("Коммиты", "Commits")),
    ]);

    hints
}

fn focus_hints(app: &App, by_week: bool) -> (Hint, &'static str) {
    let t = |a, b| app.t(a, b);
    let select = ("↑↓", t("Выбор", "Select"));
    let filter = ("←→", t("Фильтр", "Filter"));
    let empty = app.report.rows.is_empty() && app.tab != 3;

    match app.focus {
        Focus::Period => (
            ("←→", t("Период", "Period")),
            t("Выбрать период", "Set period"),
        ),
        Focus::Scope => (filter, t("Выбрать папку", "Set scope")),
        Focus::Author => (filter, t("Выбрать автора", "Set author")),
        Focus::Page => (("←→", t("Вкладка", "View")), t("К данным", "View data")),
        Focus::Projects => (select, t("Открыть проект", "Open project")),
        Focus::Records => (select, t("К рекорду", "View record")),
        Focus::Content if empty && app.data.is_empty() => {
            (("S", t("Папки", "Folders")), t("Настройки", "Settings"))
        }
        Focus::Content if empty => (("A", t("Автор", "Author")), t("Период", "Set period")),
        Focus::Content => match app.tab {
            0 => {
                let day_key = if by_week { "↑↓" } else { "[ ]" };
                ((day_key, t("День", "Day")), t("Коммиты дня", "Day commits"))
            }
            1 => (select, t("Открыть проект", "Open project")),
            2 => (("←↑↓→", t("Блок", "Panel")), t("Подробнее", "Details")),
            _ => (select, t("Действие", "View event")),
        },
    }
}
