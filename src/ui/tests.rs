use crossterm::event::{KeyCode, KeyEvent, KeyModifiers};
use jiff::{ToSpan, civil::date, tz::TimeZone};
use ratatui::backend::TestBackend;

use super::*;
use crate::menu::Page;
use crate::model::{Action, Change, Commit, Event, Profile, Repo, Snapshot};

const DEMO_EMAIL: &str = "user@example.invalid";
const DEMO_HOUR: i8 = 14;
const DEMO_DAYS: i64 = 360;
const DASHBOARD_SIZES: [(u16, u16); 7] = [
    (40, 12),
    (60, 18),
    (80, 24),
    (100, 30),
    (120, 36),
    (160, 48),
    (176, 54),
];

fn screen(app: &App, width: u16, height: u16) -> String {
    let backend = TestBackend::new(width, height);
    let mut terminal = Terminal::new(backend).unwrap();
    terminal.draw(|frame| draw(frame, app)).unwrap();

    let buffer = terminal.backend().buffer();
    let mut lines = Vec::new();
    for row in buffer.content.chunks_exact(usize::from(width)) {
        let line: String = row.iter().map(|cell| cell.symbol()).collect();
        lines.push(line.trim_end().to_owned());
    }
    lines.join("\n")
}

fn key(app: &mut App, code: KeyCode) {
    app.key(KeyEvent::new(code, KeyModifiers::NONE));
}

fn type_text(app: &mut App, text: &str) {
    for ch in text.chars() {
        key(app, KeyCode::Char(ch));
    }
}

fn example() -> App {
    let mut app = App::isolated();
    app.menus.clear();
    app.settings.reduced_motion = true;
    app.settings.roots = vec!["/demo".into()];
    app.settings.profiles = vec![Profile {
        name: "Local".into(),
        emails: vec![DEMO_EMAIL.into()],
        fingerprints: vec!["SHA256:example".into()],
    }];

    app.filter.period = Period::Year(date(2024, 1, 1));
    let zone = TimeZone::system();
    let projects = ["nightly", "spectrum", "🦀 repo"];
    for (index, name) in projects.into_iter().enumerate() {
        app.data.push(sample_repository(index, name, &zone));
    }

    app.recalculate(true);
    app
}

fn sample_repository(index: usize, name: &str, zone: &TimeZone) -> Snapshot {
    let path = std::path::Path::new("/demo").join(name);
    let repo = Repo {
        common: path.join(".git"),
        paths: vec![path.clone()],
        ..Repo::default()
    };

    let commits = sample_history(index, zone);
    let time = commits[0].time;
    let event = Event {
        time,
        email: DEMO_EMAIL.into(),
        kind: Action::Checkout,
        worktree: path,
    };

    Snapshot {
        repo,
        commits: commits.into(),
        events: vec![event],
        reflog_range: Some((time, time)),
        ..Snapshot::default()
    }
}

fn sample_history(project: usize, zone: &TimeZone) -> Vec<Commit> {
    let start = date(2024, 1, 1);
    let mut commits = Vec::new();

    // Different cycles keep the ranking stable while varying daily activity.
    let cycle = 6 - project;
    for day in 0..DEMO_DAYS {
        let local = (start + day.days()).at(DEMO_HOUR, 0, 0, 0);
        let timestamp = zone.to_timestamp(local).unwrap().as_second();
        let daily_count = (day as usize * 97 + project) % cycle;

        for sequence in 0..daily_count {
            let oid = format!("fixture-{project}-{day}-{sequence}");
            let merge = sequence == 4;
            commits.push(sample_commit(oid, timestamp, merge));
        }
    }

    commits
}

fn sample_commit(oid: String, time: i64, merge: bool) -> Commit {
    let file = Change {
        path: "src/lib.rs".into(),
        added: 10,
        deleted: 2,
        binary: false,
    };

    Commit {
        oid,
        time,
        merge,
        email: DEMO_EMAIL.into(),
        files: vec![file],
    }
}

#[test]
fn dashboard_fits_small_and_large_terminals() {
    let mut app = example();
    for (width, height) in DASHBOARD_SIZES {
        for english in [false, true] {
            app.settings.english = english;
            check_tab_labels(&mut app, width, height);
        }
    }

    assert!(screen(&app, 39, 12).contains("40×12"));
    assert!(screen(&app, 80, 11).contains("40×12"));
}

fn check_tab_labels(app: &mut App, width: u16, height: u16) {
    for tab in 0..4 {
        app.tab = tab;
        let output = screen(app, width, height);

        for label in ["lcommit-recap", "[Tab]", "[Enter]", "◆"] {
            assert!(output.contains(label), "{output}");
        }

        if width >= 80 {
            let quit = app.t("[Q] Выход", "[Q] Quit");
            assert!(output.contains(quit), "{output}");
        }
        if width == 80 && tab == 0 && !app.settings.english {
            assert!(output.contains("Дек"));
        }
    }
}

#[test]
fn each_story_fits_and_returns_to_the_dashboard() {
    let mut app = example();
    for (width, height) in DASHBOARD_SIZES {
        for english in [false, true] {
            app.settings.english = english;
            type_text(&mut app, " ");

            for chapter in 1..=6 {
                let output = screen(&app, width, height);
                assert!(output.contains(&format!("{chapter} / 6")));
                assert!(output.contains('█'));
                key(&mut app, KeyCode::Right);
            }

            assert!(app.story.is_none());
        }
    }
}

#[test]
fn keyboard_filters_profiles_search_and_back_navigation() {
    let mut app = example();
    type_text(&mut app, "ф/sha256");
    key(&mut app, KeyCode::Enter);
    assert_eq!(app.author, Author::Profile(0));

    type_text(&mut app, "f/nightly");
    key(&mut app, KeyCode::Enter);
    assert_eq!(app.report.projects.len(), 1);

    type_text(&mut app, "p");
    key(&mut app, KeyCode::End);
    key(&mut app, KeyCode::Enter);

    type_text(&mut app, "2024-01-02..2024-01-02");
    key(&mut app, KeyCode::Enter);
    assert_eq!(app.report.rows.len(), 1);
    assert!(screen(&app, 80, 24).contains("По часам"));

    key(&mut app, KeyCode::Enter);
    key(&mut app, KeyCode::Enter);
    assert!(screen(&app, 80, 24).contains("src/lib.rs"));

    key(&mut app, KeyCode::Esc);
    key(&mut app, KeyCode::Esc);
    assert!(app.menus.is_empty());

    type_text(&mut app, "ыд");
    assert!(screen(&app, 80, 24).contains("Settings"));
    key(&mut app, KeyCode::Esc);
    assert!(!app.settings.english);
    assert_eq!(app.author, Author::Profile(0));
}

fn wait_for_scan(app: &mut App) {
    use std::time::{Duration, Instant};

    let deadline = Instant::now() + Duration::from_secs(5);
    while app.active() {
        app.update();
        assert!(Instant::now() < deadline, "Scan timed out");
        std::thread::sleep(Duration::from_millis(5));
    }
}

#[test]
fn first_run_works_without_a_vault_or_existing_history() {
    let temp = tempfile::tempdir().unwrap();
    let mut app = App::isolated();
    app.settings.roots = vec![temp.path().to_path_buf()];
    app.menus.clear();
    app.open(Page::Roots);
    assert!(screen(&app, 80, 24).contains("Где искать"));

    for _ in 0..3 {
        key(&mut app, KeyCode::Enter);
        wait_for_scan(&mut app);
    }

    assert!(app.menus.is_empty());
    assert!(app.vault.is_none());
    assert_eq!(app.author, Author::All);
    assert!(screen(&app, 80, 24).contains("Нет репозиториев"));

    type_text(&mut app, "q");
    assert!(app.quit);
}

#[test]
fn untrusted_names_cannot_escape_the_terminal() {
    assert_eq!(clip("тест🚀", 5), "тест…");
    assert_eq!(clean("abc\x1b[2J\u{202e}test"), "abc�[2J�test");
}

#[test]
fn shared_identity_and_profile_selection_are_stable_across_language_changes() {
    let mut app = example();
    app.settings.profiles.clear();

    app.preview = vec![
        Repo {
            paths: vec!["/demo/work".into()],
            emails: vec!["USER@example.invalid".into()],
            ..Repo::default()
        },
        Repo {
            paths: vec!["/demo/other".into()],
            emails: vec!["user@example.invalid".into()],
            ..Repo::default()
        },
    ];

    app.open(Page::Review);
    key(&mut app, KeyCode::Enter);
    assert_eq!(app.settings.profiles.len(), 1);
    assert_eq!(app.settings.profiles[0].name, "Профиль 1");

    app.menus.clear();
    app.author = Author::Profile(0);
    type_text(&mut app, "sl");
    key(&mut app, KeyCode::Enter);
    assert_eq!(app.author, Author::Profile(0));
    assert!(app.settings.english);
    assert!(!app.report.rows.is_empty());

    let original = app.filter.period;
    type_text(&mut app, "хъ");
    assert_eq!(app.filter.period, original);
}

#[test]
fn cancelling_preview_preserves_inflight_refresh() {
    let temp = tempfile::tempdir().unwrap();
    let mut app = App::isolated();
    app.settings.roots = vec![temp.path().to_path_buf()];
    app.menus.clear();
    app.refresh();

    type_text(&mut app, "s");
    key(&mut app, KeyCode::Down);
    key(&mut app, KeyCode::Enter);
    key(&mut app, KeyCode::Enter);
    assert!(app.searching());

    for _ in 0..3 {
        key(&mut app, KeyCode::Esc);
    }
    assert!(!app.searching());
    assert!(app.active());
    assert!(app.menus.is_empty());

    wait_for_scan(&mut app);
    assert_eq!(app.progress.total, 0);
}

#[test]
fn calendar_can_show_a_long_custom_range_and_a_short_week() {
    let mut app = example();
    let active = app.day;

    app.filter.period = Period::Custom(crate::model::Span {
        start: date(1700, 1, 1),
        end: active,
    });
    app.recalculate(true);
    assert!(screen(&app, 80, 24).contains('◆'));

    app.filter.period = Period::Week(active);
    app.recalculate(true);
    assert!(screen(&app, 80, 24).contains('◆'));
}

#[test]
fn dashboard_panels_open_real_details_and_restore_focus() {
    let mut app = example();
    let day = app.day;

    key(&mut app, KeyCode::Tab);
    assert_eq!(app.focus, Focus::Projects);
    key(&mut app, KeyCode::Down);
    assert!(screen(&app, 40, 12).contains("◆ Главные проекты"));

    key(&mut app, KeyCode::Enter);
    assert!(matches!(app.menus.last().unwrap().page, Page::Project(1)));

    key(&mut app, KeyCode::Esc);
    assert_eq!(app.dashboard_project, 1);

    key(&mut app, KeyCode::Tab);
    assert_eq!(app.focus, Focus::Records);
    for index in 0..crate::app::RECORDS.len() {
        assert!(screen(&app, 40, 12).contains("◆ Рекорды"));
        key(&mut app, KeyCode::Enter);
        assert_record_target(&app, index);

        key(&mut app, KeyCode::Esc);
        assert_eq!(app.focus, Focus::Records);
        assert_eq!(app.dashboard_record, index);
        key(&mut app, KeyCode::Down);
    }

    let remaining = [
        Focus::Period,
        Focus::Scope,
        Focus::Author,
        Focus::Page,
        Focus::Content,
    ];
    for expected in remaining {
        key(&mut app, KeyCode::Tab);
        assert_eq!(app.focus, expected);
    }
    assert_eq!(app.day, day);

    key(&mut app, KeyCode::BackTab);
    assert_eq!(app.focus, Focus::Page);
    key(&mut app, KeyCode::Esc);
    assert_eq!(app.focus, Focus::Content);
}

fn assert_record_target(app: &App, index: usize) {
    use crate::menu::Subset;
    let menu = app.menus.last().unwrap();
    let report = &app.report;

    match (&menu.page, index) {
        (Page::Commits(Subset::Range(span)), 0) => {
            let days = (span.end - span.start).get_days() + 1;
            assert_eq!(days, report.streak as i32);

            let activity = report.days.range(span.start..=span.end);
            let count: usize = activity.map(|(_, commits)| commits).sum();
            assert_eq!(menu.lines().count(), count);
        }
        (Page::Commits(Subset::Day(day)), 1) => assert_eq!(*day, report.peak_day().unwrap().0),
        (Page::Commits(Subset::Hour(hour)), 2) => assert_eq!(*hour, DEMO_HOUR as usize),
        (Page::Commit(repo, commit), 3) => assert_eq!((*repo, *commit), report.rows[0]),
        _ => panic!("unexpected details for record {index}"),
    }
}

#[test]
fn resizing_a_single_terminal_preserves_selection_and_open_dialogs() {
    let mut app = example();
    let mut terminal = Terminal::new(TestBackend::new(120, 36)).unwrap();

    key(&mut app, KeyCode::Left);
    let date = app.day;
    check_resizes(&mut app, &mut terminal, |app, width, output| {
        assert_eq!(app.day, date);
        if width >= MIN_WIDTH {
            assert!(output.contains(&date.to_string()));
        }
    });

    type_text(&mut app, "2");
    key(&mut app, KeyCode::Down);
    check_resizes(&mut app, &mut terminal, |app, width, output| {
        assert_eq!(app.selected, 1);
        assert_eq!(output.contains("Выбранный проект"), width >= 100);
    });

    type_text(&mut app, "p");
    key(&mut app, KeyCode::End);
    key(&mut app, KeyCode::Enter);
    type_text(&mut app, "2024-12-01..2024-12-25");
    check_resizes(&mut app, &mut terminal, |app, width, output| {
        assert!(app.input.is_some());
        if width >= MIN_WIDTH {
            assert!(output.contains("2024-12-01..2024-12-25▏"));
        }
    });

    key(&mut app, KeyCode::Enter);
    let period = app.filter.period;

    type_text(&mut app, "c/spectrum");
    key(&mut app, KeyCode::Down);
    check_resizes(&mut app, &mut terminal, |app, width, output| {
        let menu = app.menus.last().unwrap();
        assert_eq!(menu.query.as_deref(), Some("spectrum"));
        assert_eq!(menu.selected, 1);

        if width >= MIN_WIDTH {
            assert!(output.contains("spectrum▏"));
        }
    });

    key(&mut app, KeyCode::Enter);
    check_resizes(&mut app, &mut terminal, |app, _, _| {
        assert!(matches!(app.menus.last().unwrap().page, Page::Commit(..)));
        assert_eq!(app.filter.period, period);
    });

    key(&mut app, KeyCode::Esc);
    assert_eq!(app.menus.last().unwrap().selected, 1);

    key(&mut app, KeyCode::Esc);
    key(&mut app, KeyCode::Esc);
    type_text(&mut app, "   ");
    check_resizes(&mut app, &mut terminal, |_, width, output| {
        if width >= MIN_WIDTH {
            assert!(output.contains("3 / 6"));
            assert!(output.contains("[Esc]"));
        }
    });
}

fn check_resizes(
    app: &mut App,
    terminal: &mut Terminal<TestBackend>,
    check: impl Fn(&App, u16, &str),
) {
    // Cross the minimum size in both directions without resetting the backend.
    let sizes = [
        (160, 48),
        (80, 24),
        (39, 11),
        (40, 12),
        (60, 18),
        (100, 30),
        (120, 36),
    ];

    for (width, height) in sizes {
        terminal.backend_mut().resize(width, height);
        app.resize(width, height);
        terminal.draw(|frame| draw(frame, app)).unwrap();

        let buffer = terminal.backend().buffer();
        assert_eq!(buffer.area, Rect::new(0, 0, width, height));

        let output: String = buffer.content.iter().map(|cell| cell.symbol()).collect();
        check(app, width, &output);
    }
}

#[test]
fn navigation_reflows_around_breakpoints_for_both_languages() {
    let sizes = [
        (40, 12),
        (41, 13),
        (53, 18),
        (59, 24),
        (60, 18),
        (67, 19),
        (68, 18),
        (79, 20),
        (80, 23),
        (81, 24),
        (99, 32),
        (100, 12),
        (119, 36),
        (139, 22),
        (140, 30),
        (160, 48),
    ];

    let mut app = example();
    for (width, height) in sizes {
        for english in [false, true] {
            app.settings.english = english;
            app.resize(width, height);
            app.settings.theme = match width % 3 {
                0 => Theme::Light,
                1 => Theme::Dark,
                _ => Theme::Mono,
            };

            check_analysis_navigation(&mut app, width, height);
            check_dashboard_focus(&mut app, width, height);
        }
    }
}

fn check_analysis_navigation(app: &mut App, width: u16, height: u16) {
    type_text(app, "3");
    let next = if app.columns > 1 {
        KeyCode::Right
    } else {
        KeyCode::Down
    };

    for panel in 1..=6 {
        let output = screen(app, width, height);
        assert!(output.contains(&format!("◆ {panel} ")), "{output}");
        key(app, next);
    }
}

fn check_dashboard_focus(app: &mut App, width: u16, height: u16) {
    type_text(app, "1");

    for focus in [Focus::Content, Focus::Projects, Focus::Records] {
        assert_eq!(app.focus, focus);
        let output = screen(app, width, height);
        assert!(output.contains('◆'), "{output}");

        key(app, KeyCode::Tab);
    }
}

#[test]
fn panels_keep_their_edges_and_show_real_data() {
    let mut app = example();
    let cases = [
        (40, 12, 0),
        (60, 18, 0),
        (120, 36, 0),
        (100, 20, 1),
        (80, 24, 2),
        (40, 12, 3),
    ];
    let labels = ["Коммиты", "Выбранный проект", "Языки", "Хронология"];

    for (width, height, tab) in cases {
        app.tab = tab;
        let output = screen(&app, width, height);

        assert!(output.contains('╭') && output.contains('╯'), "{output}");
        assert!(output.contains(labels[tab]), "{output}");

        if width == 120 {
            assert!(output.contains("██"));
            assert!(output.contains("Рекорды"));
        }
    }

    type_text(&mut app, "s");
    let output = screen(&app, 80, 24);
    for section in ["Источники", "Профили", "Интерфейс", "Данные"] {
        assert!(output.contains(section));
    }
}

#[test]
fn palette_preview_is_temporary_until_both_selections_are_accepted() {
    let mut app = example();
    type_text(&mut app, "s/палитра");
    key(&mut app, KeyCode::Enter);
    assert_eq!(app.settings.palette, Palette::Ocean);

    for palette in Palette::ALL {
        assert_eq!(app.visible_palette(), palette);
        assert_eq!(app.settings.palette, Palette::Ocean);

        let output = screen(&app, 40, 12);
        assert!(output.contains(palette.name()), "{output}");
        assert!(output.contains("░░▒▒▓▓██"), "{output}");
        key(&mut app, KeyCode::Down);
    }

    key(&mut app, KeyCode::Down);
    key(&mut app, KeyCode::Esc);
    assert_eq!(app.visible_palette(), Palette::Ocean);

    key(&mut app, KeyCode::Enter);
    key(&mut app, KeyCode::Down);
    key(&mut app, KeyCode::Enter);
    assert_eq!(app.settings.palette, Palette::Mint);

    // Clear the settings search, then discard the draft.
    key(&mut app, KeyCode::Esc);
    key(&mut app, KeyCode::Esc);
    assert_eq!(app.settings.palette, Palette::Ocean);

    app.settings.english = true;
    type_text(&mut app, "s/palette");
    key(&mut app, KeyCode::Enter);
    key(&mut app, KeyCode::End);
    key(&mut app, KeyCode::Enter);
    key(&mut app, KeyCode::Esc);
    key(&mut app, KeyCode::Enter);
    assert_eq!(app.settings.palette, Palette::Violet);
    assert!(app.menus.is_empty());
}

#[test]
fn every_palette_keeps_tabs_and_stories_readable() {
    let mut app = example();
    app.settings.english = true;

    for scheme in Palette::ALL {
        app.settings.palette = scheme;
        for theme in [Theme::Auto, Theme::Dark, Theme::Light, Theme::Mono] {
            app.settings.theme = theme;
            for tab in 0..4 {
                app.tab = tab;
                assert!(screen(&app, 80, 24).contains("[Tab]"));
            }

            type_text(&mut app, " ");
            assert!(screen(&app, 40, 12).contains("1 / 6"));
            key(&mut app, KeyCode::Esc);
        }
    }
}

#[test]
fn preview_limit_is_positive_editable_and_resettable() {
    let mut app = example();
    assert_eq!(app.settings.diff_limit(), 5000);

    type_text(&mut app, "s/строк до");
    key(&mut app, KeyCode::Enter);
    type_text(&mut app, "0");
    key(&mut app, KeyCode::Enter);
    assert!(app.input.is_some() && app.notice.is_some());

    key(&mut app, KeyCode::Backspace);
    type_text(&mut app, "1234");
    key(&mut app, KeyCode::Enter);
    assert_eq!(app.settings.diff_limit(), 1234);

    key(&mut app, KeyCode::Enter);
    key(&mut app, KeyCode::Enter);
    assert_eq!(app.settings.diff_limit(), 5000);
}

#[test]
fn limita_adds_a_story_and_a_line_only_for_the_whole_picture() {
    let mut app = example();
    assert_eq!(app.story_pages(), 6);
    app.activity = Some(crate::limita::sample());
    assert_eq!(app.story_pages(), 7);

    for (width, height) in DASHBOARD_SIZES {
        for (english, unit) in [(false, "млн токенов"), (true, "million tokens")] {
            app.settings.english = english;
            app.story = Some(6);
            let output = screen(&app, width, height);
            assert!(
                output.contains("7 / 7") && output.contains(unit),
                "{output}"
            );
            assert!(output.contains("Opus 5.5") && output.contains("2024-12-28"));
            key(&mut app, KeyCode::Right);
            assert!(app.story.is_none());
            check_analysis_navigation(&mut app, width, height);
        }
    }
    type_text(&mut app, "3");
    assert!(screen(&app, 120, 40).contains("3 500 000"));

    app.filter.scope = Scope::Folder("/demo".into());
    app.recalculate(true);
    assert_eq!(app.story_pages(), 6);
    app.filter.scope = Scope::All;
    app.author = Author::All;
    app.recalculate(true);
    assert_eq!(app.story_pages(), 6);
    assert!(!screen(&app, 120, 40).contains("3 500 000"));
}
