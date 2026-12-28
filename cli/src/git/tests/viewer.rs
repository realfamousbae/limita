use crossterm::event::{KeyCode, KeyEvent, KeyModifiers};
use ratatui::{Terminal, backend::TestBackend};
use std::time::{Duration, Instant};

use super::*;
use crate::{
    app::{App, Author},
    menu::Page,
    model::Period,
    ui,
    viewer::Status,
};

fn example(root: &Path) -> App {
    init(root);

    fs::write(root.join("a file.txt"), "one\nremove ме\nthree\n").unwrap();
    let first = commit_tree(root, &[], "base");
    update(root, &first, "create");

    fs::write(root.join("a file.txt"), "one\nnew value\nthree\n").unwrap();
    fs::write(
        root.join("b.rs"),
        format!("{}needle\nneedle needle\n", "箱".repeat(90)),
    )
    .unwrap();
    fs::write(root.join("Cargo.lock"), "IGNORED_FOR_STATS\n").unwrap();
    let next = commit_tree(root, &[&first], "change");
    update(root, &next, "edit");

    let repo = discover_one(root);
    let snapshot = scan(&repo, None).unwrap();
    let commit = snapshot.commits.iter().position(|c| c.oid == next).unwrap();

    let mut app = App::isolated();
    app.data = vec![snapshot];
    app.menus.clear();
    app.author = Author::All;
    app.filter.period = Period::All;
    app.recalculate(true);
    app.open(Page::Commit(0, commit));
    app
}

fn press(app: &mut App, key: KeyCode) {
    app.key(KeyEvent::new(key, KeyModifiers::NONE));
}

fn type_text(app: &mut App, text: &str) {
    for ch in text.chars() {
        press(app, KeyCode::Char(ch));
    }
}

fn wait_for(app: &mut App, expected: Status) {
    let start = Instant::now();
    loop {
        app.update();
        let state = app.viewer.as_ref().unwrap().status;
        if state != Status::Loading {
            assert_eq!(state, expected);
            return;
        }
        assert!(start.elapsed() < Duration::from_secs(8));
        std::thread::sleep(Duration::from_millis(2));
    }
}

fn screen(app: &mut App, width: u16, height: u16) -> String {
    app.resize(width, height);
    let mut terminal = Terminal::new(TestBackend::new(width, height)).unwrap();
    terminal.draw(|frame| ui::draw(frame, app)).unwrap();

    let buffer = terminal.backend().buffer();
    let mut rendered = Vec::new();
    for row in buffer.content.chunks_exact(width as usize) {
        let text: String = row.iter().map(|cell| cell.symbol()).collect();
        rendered.push(text.trim_end().to_owned());
    }
    rendered.join("\n")
}

#[test]
fn full_patch_stops_at_limit_then_resumes_once_and_stays_out_of_storage() {
    let tmp = tempdir().unwrap();
    let mut app = example(tmp.path());
    let saved = serde_json::to_string(&app.data).unwrap();
    assert!(!saved.contains("IGNORED_FOR_STATS"));

    app.settings.diff_line_limit = std::num::NonZeroUsize::new(8);
    type_text(&mut app, "в");
    wait_for(&mut app, Status::Paused);
    assert_eq!(app.viewer.as_ref().unwrap().patch.lines.len(), 8);

    for (width, height) in [(40, 12), (80, 24), (120, 36), (160, 48)] {
        let output = screen(&mut app, width, height);
        assert!(output.contains("[L]"), "{output}");
    }

    press(&mut app, KeyCode::End);
    let cursor = app.viewer.as_ref().unwrap().cursor;
    type_text(&mut app, "l");
    assert_eq!(app.viewer.as_ref().unwrap().confirm, Some(false));
    let dialog = screen(&mut app, 40, 12);
    assert!(dialog.contains("Отмена") && dialog.contains("Загрузить"));

    press(&mut app, KeyCode::Enter);
    assert_eq!(app.viewer.as_ref().unwrap().status, Status::Paused);

    type_text(&mut app, "д");
    press(&mut app, KeyCode::Right);
    press(&mut app, KeyCode::Enter);
    wait_for(&mut app, Status::Done);

    let view = app.viewer.as_ref().unwrap();
    assert_eq!(view.cursor, cursor);
    assert_eq!(view.patch.files.len(), 3);
    let changed = view
        .patch
        .lines
        .iter()
        .any(|line| line.text == "+IGNORED_FOR_STATS");
    assert!(changed);
    assert_eq!(serde_json::to_string(&app.data).unwrap(), saved);

    press(&mut app, KeyCode::Home);
    type_text(&mut app, "]");
    let view = app.viewer.as_ref().unwrap();
    assert_eq!(view.patch.file_at(view.cursor), Some(1));

    type_text(&mut app, "[");
    assert_eq!(app.viewer.as_ref().unwrap().cursor, 0);
    press(&mut app, KeyCode::Esc);
    assert!(app.viewer.is_none());

    type_text(&mut app, "d");
    wait_for(&mut app, Status::Paused);
    type_text(&mut app, "l");
    press(&mut app, KeyCode::Tab);
    press(&mut app, KeyCode::Enter);
    press(&mut app, KeyCode::Esc);
    assert_eq!(app.viewer.as_ref().unwrap().status, Status::Cancelled);

    press(&mut app, KeyCode::Esc);
    assert!(app.viewer.is_none());
}

#[test]
fn file_diff_modes_and_cursor_survive_reflow() {
    let tmp = tempdir().unwrap();
    let mut app = example(tmp.path());

    type_text(&mut app, "/a file");
    press(&mut app, KeyCode::Enter);
    wait_for(&mut app, Status::Done);

    let view = app.viewer.as_ref().unwrap();
    assert_eq!(view.file.as_deref(), Some("a file.txt"));
    assert_eq!(view.patch.files.len(), 1);
    assert!(view.patch.lines.iter().all(|l| !l.text.contains("needle")));

    let output = screen(&mut app, 120, 24);
    println!("{output}");
    let paired = output
        .lines()
        .any(|line| line.contains("-remove") && line.contains("+new value"));
    assert!(paired);
    assert!(output.contains("Было") && output.contains("Стало"));

    type_text(&mut app, "/new value");
    press(&mut app, KeyCode::Enter);
    let cursor = app.viewer.as_ref().unwrap().cursor;

    for (width, height) in [
        (40, 12),
        (79, 17),
        (80, 24),
        (109, 31),
        (110, 12),
        (120, 36),
    ] {
        let output = screen(&mut app, width, height);
        let view = app.viewer.as_ref().unwrap();
        assert_eq!(view.cursor, cursor);
        assert_eq!(view.split(width), width >= 110);
        assert!(output.contains("new value"), "{output}");
    }

    type_text(&mut app, "v");
    assert!(!app.viewer.as_ref().unwrap().split(120));

    type_text(&mut app, "v");
    assert!(app.viewer.as_ref().unwrap().split(80));
    assert!(!app.viewer.as_ref().unwrap().split(79));

    type_text(&mut app, "v");
    assert!(app.viewer.as_ref().unwrap().auto());

    press(&mut app, KeyCode::Esc);
    let dialog = app.menus.last().unwrap();
    assert_eq!(dialog.query.as_deref(), Some("a file"));
    assert_eq!(dialog.lines().count(), 1);
}

#[test]
fn search_scroll_and_reverse_lookup_unicode() {
    let tmp = tempdir().unwrap();
    let mut app = example(tmp.path());
    app.settings.english = true;

    type_text(&mut app, "d");
    wait_for(&mut app, Status::Done);
    app.resize(40, 12);

    type_text(&mut app, "/needle");
    press(&mut app, KeyCode::Enter);
    let view = app.viewer.as_ref().unwrap();
    let first = view.cursor;
    assert!(view.horizontal > 150);
    assert!(screen(&mut app, 40, 12).contains("needle"));

    type_text(&mut app, "n");
    assert_eq!(app.viewer.as_ref().unwrap().cursor, first + 1);

    type_text(&mut app, "n");
    let view = app.viewer.as_ref().unwrap();
    assert_eq!(view.cursor, first + 1);
    assert_eq!(view.match_count(), 3);
    assert_eq!(view.current_match(), Some(2));
    assert_eq!(view.match_offset(first + 1), Some(8));

    type_text(&mut app, "N");
    type_text(&mut app, "N");
    assert_eq!(app.viewer.as_ref().unwrap().cursor, first);

    press(&mut app, KeyCode::Home);
    press(&mut app, KeyCode::PageDown);
    assert_eq!(app.viewer.as_ref().unwrap().cursor, 6);
    press(&mut app, KeyCode::PageUp);
    assert_eq!(app.viewer.as_ref().unwrap().cursor, 0);

    press(&mut app, KeyCode::Right);
    assert!(app.viewer.as_ref().unwrap().horizontal > 0);
    press(&mut app, KeyCode::Left);
    assert_eq!(app.viewer.as_ref().unwrap().horizontal, 0);

    press(&mut app, KeyCode::Esc);
    assert!(app.viewer.is_none());
}
