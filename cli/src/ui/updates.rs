use super::*;
use crate::updates::{Action, Channel, Error, Panel, VERSION};
use ratatui::widgets::Clear;

const PANEL_WIDTH: u16 = 62;
const OVERVIEW_HEIGHT: u16 = 19;
const PROGRESS_HEIGHT: u16 = 10;
const PROMPT_HEIGHT: u16 = 9;
const MIB: f64 = 1024.0 * 1024.0;

pub(super) fn badge(app: &App, room: usize) -> String {
    let update = &app.updater;
    let Some(release) = &update.available else {
        return String::new();
    };

    let version = &release.version;
    if update.announcement.is_some() && !app.settings.reduced_motion {
        let label = app.t("Доступна версия", "New version");
        let announcement = format!("[U] ↑ {label} {version}");
        if announcement.width() <= room {
            return announcement;
        }
    }

    let short = if update.downloading() {
        let percent = update.received() * 100 / update.size().max(1);
        format!("[U] {percent}%")
    } else if update.ready.is_some() {
        app.t("[U] Установить", "[U] Install").into()
    } else {
        format!("[U] ↑ {version}")
    };

    if short.width() <= room {
        return short;
    }
    if room >= 4 {
        return "[U]↑".into();
    }

    String::new()
}

pub(super) fn draw(frame: &mut Frame, app: &App, full: Rect, ink: Ink, view: Panel) {
    let modal = full.inner(Margin::new(0, 1));
    let backdrop = Style::new()
        .fg(ink.muted)
        .dim()
        .remove_modifier(Modifier::REVERSED | Modifier::BOLD);
    frame.buffer_mut().set_style(modal, backdrop);

    let (title, height) = panel_heading(app, view);
    let outer = centered_panel(modal, height);
    frame.render_widget(Clear, outer);

    let inner = panel(frame, outer, ink, title, true, "Stable");
    let body = inner.inner(Margin::new(1, 0));
    match view {
        Panel::Overview if app.updater.downloading() => progress(frame, app, body, ink),
        Panel::Overview => overview(frame, app, body, ink),
        Panel::Notes => notes(frame, app, body, ink),
        Panel::Success => success(frame, app, body, ink),
        Panel::Confirm | Panel::Intro => confirmation(frame, app, body, ink, view),
    }

    footer(frame, app, full, ink, view);
}

fn panel_heading(app: &App, view: Panel) -> (&'static str, u16) {
    match view {
        Panel::Intro => (
            app.t("Автопроверка обновлений", "Automatic checks"),
            PROMPT_HEIGHT,
        ),
        Panel::Notes => (app.t("Что нового", "What's new"), OVERVIEW_HEIGHT),
        Panel::Success => (
            app.t("Обновление завершено", "Update complete"),
            PROMPT_HEIGHT,
        ),
        Panel::Confirm => (
            app.t("Установить обновление?", "Install update?"),
            PROMPT_HEIGHT,
        ),
        Panel::Overview => {
            let title = app.t("Обновление lcommit-recap", "Update lcommit-recap");
            let height = if app.updater.downloading() {
                PROGRESS_HEIGHT
            } else {
                OVERVIEW_HEIGHT
            };
            (title, height)
        }
    }
}

fn centered_panel(area: Rect, preferred_height: u16) -> Rect {
    let width = area.width.min(PANEL_WIDTH);
    let height = area.height.min(preferred_height);

    let x = area.x + (area.width - width) / 2;
    let y = area.y + (area.height - height) / 2;
    Rect::new(x, y, width, height)
}

fn footer(frame: &mut Frame, app: &App, area: Rect, ink: Ink, view: Panel) {
    let line = Rect::new(area.x + 1, area.bottom() - 1, area.width - 2, 1);
    frame.render_widget(Clear, line);

    let close = ("Esc", app.t("Закрыть", "Close"));
    let cancel = ("Esc", app.t("Отмена", "Cancel"));
    let accept = ("Enter", app.t("Выбрать", "Select"));

    let hints = match view {
        Panel::Overview if app.updater.downloading() => {
            vec![cancel, ("U", app.t("Свернуть", "Minimize"))]
        }
        Panel::Overview => vec![accept, close, ("↑↓", app.t("Выбор", "Select"))],
        Panel::Notes => vec![("↑↓", app.t("Листать", "Scroll")), close],
        Panel::Success => vec![("Enter", app.t("Продолжить", "Continue"))],
        Panel::Confirm | Panel::Intro => vec![("←→", app.t("Выбор", "Select")), accept, cancel],
    };

    chrome::keys(frame, line, ink, &hints);
}

fn row(frame: &mut Frame, area: Rect, offset: u16, text: impl AsRef<str>, style: impl Into<Style>) {
    if offset < area.height {
        print(frame, area.x, area.y + offset, area.width, text, style);
    }
}

fn overview(frame: &mut Frame, app: &App, body: Rect, ink: Ink) {
    let update = &app.updater;
    let actions = update.actions();

    // Reserve room for the version and status even when a short window
    // needs to scroll the action list. Cargo needs two more instruction rows.
    let show_instructions = update.channel == Channel::Source && update.available.is_some();
    let required = if show_instructions { 4 } else { 2 };
    let remaining = body.height.saturating_sub(actions.len() as u16);
    let header_height = remaining.max(required);

    let summary = Rect {
        height: header_height,
        ..body
    };
    let list = Rect::new(
        body.x,
        summary.bottom(),
        body.width,
        body.height - header_height,
    );
    draw_summary(frame, app, summary, ink);
    draw_actions(frame, app, list, ink, &actions);
}

fn draw_summary(frame: &mut Frame, app: &App, area: Rect, ink: Ink) {
    let update = &app.updater;
    let mut version = format!("v{VERSION}");
    if let Some(release) = &update.available {
        version.push_str(&format!("  →  v{}", release.version));
    }

    let heading = format!("{version}   {}", update.channel.name());
    row(frame, area, 0, heading, Style::new().fg(ink.accent).bold());
    let color = if update.error.is_some() {
        ink.bad
    } else {
        ink.fg
    };
    row(frame, area, 1, status(app), color);

    let source = update.channel == Channel::Source && update.available.is_some();
    let show_timestamp = area.height >= 4 && (!source || area.height >= 6);
    if show_timestamp {
        let time = match app.settings.updates.checked {
            Some(value) => crate::app::date(value).strftime("%F %R").to_string(),
            None => "—".to_string(),
        };
        let label = app.t("Последняя проверка", "Last check");
        row(frame, area, 2, format!("{label}  {time}"), ink.muted);
    }

    let Some(release) = &update.available else {
        return;
    };
    if source {
        let first = if show_timestamp { 4 } else { 2 };
        let hint = app.t(
            "Обновите из исходников через Cargo",
            "Update from source with Cargo",
        );
        row(frame, area, first, hint, ink.hot);
        row(
            frame,
            area,
            first + 1,
            "cargo install --path . --locked",
            ink.fg,
        );
        return;
    }

    if area.height >= 6 {
        let size = update.size() as f64 / MIB;
        let verified = app.t("Подпись проверена", "Signature verified");
        let info = format!("{}   {size:.1} MiB   {verified}", release.date);
        row(frame, area, 4, info, ink.good);

        let visible_lines = usize::from(area.height - 6);
        for (index, line) in note_text(app).lines().take(visible_lines).enumerate() {
            row(frame, area, 5 + index as u16, line, ink.muted);
        }
    }
}

fn status(app: &App) -> &'static str {
    let update = &app.updater;
    if update.offline {
        return app.t("Сеть отключена · --offline", "Network disabled · --offline");
    }
    if update.checking() {
        return app.t("Проверяю GitHub Releases…", "Checking GitHub Releases…");
    }
    if let Some(error) = update.error {
        return failure(app, error);
    }

    if update.ready.is_some() {
        return app.t(
            "Пакет проверен и готов к установке",
            "Verified package ready to install",
        );
    }
    if update.available.is_some() {
        return app.t("Доступна новая версия", "New version available");
    }

    app.t("Установлена последняя версия", "Up to date")
}

fn draw_actions(frame: &mut Frame, app: &App, area: Rect, ink: Ink, actions: &[Action]) {
    let visible = usize::from(area.height);
    let selected = app.updater.selected;
    let first = window(selected, actions.len(), visible);

    for (index, &action) in actions.iter().enumerate().skip(first).take(visible) {
        let focused = index == selected;
        let marker = if focused { "›" } else { " " };
        let label = action_label(app, action);
        let text = format!("{marker} {label} ");

        row(
            frame,
            area,
            (index - first) as u16,
            text,
            ink.label(focused),
        );
    }
}

fn action_label(app: &App, action: Action) -> &'static str {
    match action {
        Action::Download => app.t("Скачать и установить", "Download and install"),
        Action::Install => app.t("Установить пакет", "Install package"),
        Action::Later => app.t("Напомнить через сутки", "Remind me tomorrow"),
        Action::Skip => app.t("Пропустить эту версию", "Skip this version"),
        Action::Notes => app.t("Что нового", "What's new"),
        Action::Open => app.t("Открыть GitHub Release", "Open GitHub Release"),
        Action::Check => app.t("Проверить сейчас", "Check now"),
        Action::Close => app.t("Закрыть", "Close"),
    }
}

fn note_text(app: &App) -> &str {
    let Some(release) = &app.updater.available else {
        return app.t(
            include_str!(concat!(
                "../../docs/releases/",
                env!("CARGO_PKG_VERSION"),
                ".ru.md"
            )),
            include_str!(concat!(
                "../../docs/releases/",
                env!("CARGO_PKG_VERSION"),
                ".en.md"
            )),
        );
    };
    if app.settings.english {
        &release.notes.en
    } else {
        &release.notes.ru
    }
}

impl App {
    pub(crate) fn notes_scroll_limit(&self) -> usize {
        let (width, height) = self.viewport;
        let screen = Rect::new(0, 0, width, height);
        let modal = screen.inner(Margin::new(0, 1));
        let panel = centered_panel(modal, OVERVIEW_HEIGHT);
        let content = panel.inner(Margin::new(2, 1));

        let lines = self.release_notes(content.width);
        lines.len().saturating_sub(usize::from(content.height))
    }

    pub(crate) fn release_notes(&self, width: u16) -> Vec<String> {
        let mut lines = Vec::new();

        for paragraph in note_text(self).lines() {
            let mut line = String::new();
            let mut used = 0;

            for c in clean(paragraph).chars() {
                let columns = c.width().unwrap_or_default();
                if used + columns > width as usize {
                    lines.push(std::mem::take(&mut line));
                    used = 0;
                }

                used += columns;
                line.push(c);
            }

            lines.push(line);
        }

        lines
    }
}

fn notes(frame: &mut Frame, app: &App, body: Rect, ink: Ink) {
    let lines = app.release_notes(body.width);
    if lines.is_empty() {
        let fallback = app.t(
            "Подробности на GitHub Releases",
            "See GitHub Releases for details",
        );
        row(frame, body, 1, fallback, ink.muted);
        return;
    }

    let visible = usize::from(body.height).min(lines.len());
    let first = app.updater.selected.min(lines.len() - visible);
    let page = &lines[first..first + visible];

    for (offset, line) in page.iter().enumerate() {
        row(frame, body, offset as u16, line, ink.fg);
    }
}

fn progress(frame: &mut Frame, app: &App, body: Rect, ink: Ink) {
    let update = &app.updater;
    let total = update.size().max(1);
    let received = update.received().min(total);

    let label = if update.cancelling() {
        app.t("Останавливаю загрузку…", "Cancelling download…")
    } else if received == total {
        app.t("Проверяю SHA-256…", "Verifying SHA-256…")
    } else {
        app.t("Скачивание обновления", "Downloading update")
    };
    row(frame, body, 0, label, ink.fg);

    let width = usize::from(body.width) - 6;
    let blocks = bar(received as usize, total as usize, width);
    let percent = received * 100 / total;
    row(frame, body, 2, blocks, ink.heat);
    print(
        frame,
        body.right() - 5,
        body.y + 2,
        5,
        format!("{percent:>3}%"),
        ink.fg,
    );

    let elapsed = update
        .started
        .map_or(0.0, |start| start.elapsed().as_secs_f64());
    let downloaded_mib = received as f64 / MIB;
    let total_mib = total as f64 / MIB;
    let speed = downloaded_mib / elapsed.max(0.1);
    let summary = format!("{downloaded_mib:.1} / {total_mib:.1} MiB   {speed:.1} MiB/s");
    row(frame, body, 3, summary, ink.muted);

    let verified = app.t("✓ Подпись версии проверена", "✓ Release signature verified");
    let next = app.t("○ Проверка файла и установка", "○ Check file and install");
    row(frame, body, 5, verified, ink.good);
    row(frame, body, 6, next, ink.muted);
}

fn success(frame: &mut Frame, app: &App, body: Rect, ink: Ink) {
    let message = app.t("Новая версия запущена", "Running the new version");
    let hints = app.t(
        "[Enter] Продолжить  [N] Что нового",
        "[Enter] Continue  [N] What's new",
    );

    row(
        frame,
        body,
        1,
        format!("✓ lcommit-recap {VERSION}"),
        ink.good,
    );
    row(frame, body, 3, message, ink.fg);
    row(frame, body, 5, hints, ink.accent);
}

fn confirmation(frame: &mut Frame, app: &App, body: Rect, ink: Ink, view: Panel) {
    let choices = if view == Panel::Intro {
        let question = app.t(
            "Проверять GitHub каждые три часа?",
            "Check GitHub every three hours?",
        );
        let privacy = app.t(
            "Данные Git остаются на устройстве.",
            "Git data stays on this device.",
        );
        let settings = app.t(
            "Настройку можно изменить в [S].",
            "Change this later in [S].",
        );

        row(frame, body, 0, question, ink.fg);
        row(frame, body, 2, privacy, ink.muted);
        row(frame, body, 3, settings, ink.muted);

        [app.t("Включить", "Enable"), app.t("Отключить", "Disable")]
    } else {
        let size = app.updater.size() as f64 / MIB;
        let package = format!("{}   {size:.1} MiB", app.updater.channel.name());
        let restart = app.t(
            "После загрузки утилита закроется.",
            "The app will close after download.",
        );
        let approval = app.t(
            "Могут потребоваться права админа.",
            "System approval may be needed.",
        );

        row(frame, body, 0, package, ink.fg);
        row(frame, body, 2, restart, ink.muted);
        row(frame, body, 3, approval, ink.muted);

        [app.t("Отмена", "Cancel"), app.t("Установить", "Install")]
    };

    let button = |index: usize| {
        let label = format!(" {} ", choices[index]);
        Span::styled(label, ink.label(app.updater.selected == index))
    };
    let buttons = Line::from(vec![button(0), "    ".into(), button(1)]).centered();
    let line = Rect::new(body.x, body.bottom() - 2, body.width, 1);
    frame.render_widget(buttons, line);
}

fn failure(app: &App, error: Error) -> &'static str {
    match error {
        Error::Network => app.t(
            "GitHub недоступен. Повторите позже.",
            "GitHub unavailable. Retry later.",
        ),
        Error::Unavailable => app.t("Нет пакета для этой системы", "No release for this system"),
        Error::Invalid => app.t("Некорректные данные релиза", "Invalid release data"),
        Error::Storage => app.t("Не удалось сохранить пакет", "Cannot save the package"),
        Error::Signature => app.t(
            "Подпись релиза не подтверждена",
            "Release signature rejected",
        ),
        Error::Integrity => app.t("Контрольная сумма не совпадает", "Checksum mismatch"),
        Error::Cancelled => app.t("Загрузка отменена", "Download cancelled"),
        Error::Launch => app.t("Не удалось открыть браузер", "Cannot open browser"),
    }
}
