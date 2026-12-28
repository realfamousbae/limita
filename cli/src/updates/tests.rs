use std::io::{BufRead, BufReader, Write};
use std::net::TcpListener;
use std::thread;

use base64::{Engine, engine::general_purpose::STANDARD};
use crossterm::event::KeyCode;
use ed25519_dalek::{Signer, SigningKey};
use ratatui::{Terminal, backend::TestBackend};
use sha2::{Digest, Sha256};

use super::*;

const TEST_VERSION: &str = "99.0.0";
const CONTENT: &[u8] = b"mock release content";

fn signing_key() -> SigningKey {
    let mut bytes = [0; 32];
    getrandom::fill(&mut bytes).unwrap();
    SigningKey::from_bytes(&bytes)
}

fn manifest(version: &str) -> String {
    let suffix = Channel::Portable.suffix().unwrap();
    let name = format!("lcommit-recap-{version}-{suffix}");
    let sha256 = format!("{:x}", Sha256::digest(CONTENT));

    let manifest = serde_json::json!({
        "version": version,
        "date": "2026-12-19",
        "notes": { "ru": "Тест", "en": "Test" },
        "assets": [{
            "name": name,
            "size": CONTENT.len(),
            "sha256": sha256
        }]
    });
    manifest.to_string()
}

enum SignatureState {
    Valid,
    Corrupt,
}

// Only a test build can inject a loopback endpoint and a throwaway key.
fn server(version: &str, payload: &[u8], state: SignatureState) -> Feed {
    let listener = TcpListener::bind("127.0.0.1:0").unwrap();
    let address = listener.local_addr().unwrap();
    let base = format!("http://{address}/releases");

    let key = signing_key();
    let body = manifest(version).into_bytes();
    let mut signature = key.sign(&body).to_bytes();
    if matches!(state, SignatureState::Corrupt) {
        signature[0] ^= 1;
    }

    let encoded = STANDARD.encode(signature);
    let mut routes = vec![
        ("/releases/latest/download/latest.json".to_string(), body),
        (
            "/releases/latest/download/latest.json.sig".to_string(),
            encoded.into_bytes(),
        ),
    ];

    if !payload.is_empty() {
        let suffix = Channel::Portable.suffix().unwrap();
        let asset = format!("/releases/download/v{version}/lcommit-recap-{version}-{suffix}");
        routes.push((asset, payload.to_vec()));
    }

    thread::spawn(move || {
        for (path, bytes) in routes {
            respond(&listener, &path, &bytes);
        }
    });

    Feed::fixture(base, key.verifying_key(), Channel::Portable)
}

fn respond(listener: &TcpListener, path: &str, bytes: &[u8]) {
    let (mut socket, _) = listener.accept().unwrap();
    let mut reader = BufReader::new(&socket);
    let mut request = String::new();
    reader.read_line(&mut request).unwrap();
    assert!(request.starts_with(&format!("GET {path} ")));

    loop {
        let mut header = String::new();
        let length = reader.read_line(&mut header).unwrap();
        if length == 0 || header == "\r\n" {
            break;
        }
    }

    let size = bytes.len();
    let headers = format!("HTTP/1.1 200 OK\r\nContent-Length: {size}\r\nConnection: close\r\n\r\n");
    socket.write_all(headers.as_bytes()).unwrap();
    let _ = socket.write_all(bytes);
}

#[test]
fn signed_release_download_matches_exact_bytes() {
    let feed = server(TEST_VERSION, CONTENT, SignatureState::Valid);
    let signed = feed.check().unwrap().signed;
    let progress = Progress::default();

    let package = feed.download(&signed, &progress).unwrap();
    let path = package.location.clone();
    assert_eq!(std::fs::read(&path).unwrap(), CONTENT);
    assert_eq!(package.version, TEST_VERSION);

    drop(package);
    assert!(!path.exists());
}

#[test]
fn invalid_signature_stops_the_release_check() {
    let feed = server(TEST_VERSION, &[], SignatureState::Corrupt);
    assert_eq!(feed.check().unwrap_err(), Error::Signature);
}

#[test]
fn modified_or_oversized_downloads_fail_verification() {
    let changed = b"MOCK RELEASE CONTENT".as_slice();
    let oversized = b"MOCK RELEASE CONTENT!".as_slice();

    for bytes in [changed, oversized] {
        let feed = server(TEST_VERSION, bytes, SignatureState::Valid);
        let signed = feed.check().unwrap().signed;
        let progress = Progress::default();

        let result = feed.download(&signed, &progress);
        assert!(matches!(result, Err(Error::Integrity)));
    }
}

#[test]
fn cancelled_download_stops_before_requesting_the_package() {
    let feed = server(TEST_VERSION, &[], SignatureState::Valid);
    let signed = feed.check().unwrap().signed;
    let progress = Progress::default();
    progress.cancel.store(true, Ordering::Relaxed);

    let result = feed.download(&signed, &progress);
    assert!(matches!(result, Err(Error::Cancelled)));
}

#[test]
fn only_new_stable_releases_are_offered() {
    for version in [VERSION, "0.0.1", "99.0.0-rc.1", "99.0.0+build"] {
        let feed = server(version, &[], SignatureState::Valid);
        let signed = feed.check().unwrap().signed;
        assert!(feed.parse(&signed).unwrap().is_none());
    }
}

#[test]
fn scheduling_respects_consent_and_the_check_interval() {
    let mut prefs = Preferences::default();
    let now = 500;
    assert!(!prefs.due(now));

    prefs.disclosed = true;
    prefs.attempted = Some(now);
    let next = now + CHECK_INTERVAL_SECONDS;
    assert!(!prefs.due(next - 1));
    assert!(prefs.due(next));

    prefs.disabled = true;
    assert!(!prefs.due(next));
}

#[test]
fn offline_blocks_manual_and_scheduled_checks() {
    let mut app = App::isolated();
    app.menus.clear();
    app.settings.updates.disclosed = true;

    app.update_release();
    app.show_updates();

    assert!(app.updater.job.is_none());
    assert_eq!(app.updater.actions(), vec![Action::Close]);
}

fn online_app(channel: Channel) -> App {
    let memory_only = true;
    let offline = false;
    let mut app = App::new(memory_only, offline);
    app.menus.clear();
    app.updater.channel = channel;
    app
}

fn available_update(channel: Channel) -> App {
    let mut app = online_app(channel);
    let release = serde_json::from_str(&manifest(TEST_VERSION)).unwrap();
    app.updater.available = Some(release);
    app.updater.show(Panel::Overview);
    app
}

#[test]
fn source_builds_can_defer_an_update_but_cannot_install_it() {
    let mut app = available_update(Channel::Source);
    assert!(!app.updater.actions().contains(&Action::Download));

    app.update_action(Action::Later);
    assert!(!app.updater.badge(&app.settings.updates));

    let tomorrow = Timestamp::now().as_second() + REMINDER_SECONDS + 1;
    assert!(!app.settings.updates.hidden(TEST_VERSION, tomorrow));

    app.update_action(Action::Skip);
    assert!(app.settings.updates.hidden(TEST_VERSION, i64::MAX));
    assert!(!app.settings.updates.hidden("100.0.0", 0));
}

#[test]
fn update_panels_fit_both_languages() {
    let mut app = available_update(Channel::Portable);
    for english in [false, true] {
        app.settings.english = english;

        for (width, height) in [(40, 12), (80, 24), (120, 36)] {
            let backend = TestBackend::new(width, height);
            let mut terminal = Terminal::new(backend).unwrap();
            assert_panel_labels(&mut app, &mut terminal);
        }
    }
}

fn assert_panel_labels(app: &mut App, terminal: &mut Terminal<TestBackend>) {
    let panels = [
        Panel::Overview,
        Panel::Confirm,
        Panel::Notes,
        Panel::Success,
        Panel::Intro,
    ];

    for panel in panels {
        app.updater.show(panel);
        terminal.draw(|frame| crate::ui::draw(frame, app)).unwrap();

        let cells = &terminal.backend().buffer().content;
        let screen: String = cells.iter().map(|cell| cell.symbol()).collect();
        assert!(screen.contains("◆"));

        if panel == Panel::Overview {
            let action = app.t("Скачать и установить", "Download and install");
            assert!(screen.contains(TEST_VERSION));
            assert!(screen.contains(action));
        }
    }
}

#[test]
fn confirmation_defaults_to_cancel_and_network_errors_clear_the_offer() {
    let mut app = available_update(Channel::Portable);

    app.update_key(KeyCode::Enter);
    assert_eq!(app.updater.panel, Some(Panel::Confirm));

    app.update_key(KeyCode::Enter);
    assert!(!app.updater.downloading());
    assert!(app.updater.handoff.is_none());

    app.update_result(Message::Checked(Err(Error::Network)), 100);
    assert_eq!(app.updater.error, Some(Error::Network));
    assert!(app.updater.available.is_none());
    assert!(app.updater.handoff.is_none());
}

fn wait_for_job(app: &mut App) {
    let deadline = Instant::now() + Duration::from_secs(10);
    while app.updater.job.is_some() {
        assert!(Instant::now() < deadline, "Updater took too long");
        app.update_release();
        thread::sleep(Duration::from_millis(5));
    }
}

#[test]
fn scheduled_check_and_minimized_download_require_separate_consent() {
    let mut app = online_app(Channel::Portable);
    app.settings.updates.disclosed = true;
    app.updater.feed = server(TEST_VERSION, CONTENT, SignatureState::Valid);

    // The first tick restores preferences, the second schedules the check.
    app.update_release();
    app.update_release();
    wait_for_job(&mut app);

    assert!(app.updater.announcement.is_some());
    assert!(app.updater.badge(&app.settings.updates));
    assert!(!app.updater.visible());
    assert!(!app.updater.downloading());

    app.show_updates();
    app.update_key(KeyCode::Enter);
    assert_eq!(app.updater.panel, Some(Panel::Confirm));

    app.update_key(KeyCode::Right);
    app.update_key(KeyCode::Enter);
    app.update_key(KeyCode::Char('u'));
    wait_for_job(&mut app);

    assert!(app.updater.ready.is_some());
    assert!(!app.quit);

    app.show_updates();
    app.update_key(KeyCode::Enter);
    assert!(app.quit);
    assert!(app.updater.handoff.is_some());
    assert_eq!(app.settings.updates.pending.as_deref(), Some(TEST_VERSION));
}

#[test]
fn an_existing_version_does_not_claim_success_for_another_release() {
    let mut app = App::isolated();
    app.menus.clear();

    app.settings.updates.pending = Some(TEST_VERSION.into());
    app.initialize_updates();
    assert!(!app.updater.visible());

    app.settings.updates.pending = Some(VERSION.into());
    app.initialize_updates();
    assert_eq!(app.updater.panel, Some(Panel::Success));

    app.update_key(KeyCode::Char('n'));
    assert_eq!(app.updater.panel, Some(Panel::Notes));
    assert!(!app.release_notes(36).is_empty());
    assert!(app.updater.job.is_none());
}

#[test]
fn offline_setup_does_not_grant_future_consent() {
    let mut app = App::isolated();
    app.settings.roots = vec!["/demo".into()];

    let wizard = app.menus.last().unwrap();
    assert!(wizard.lines().any(|label| label.contains("--offline")));

    app.menus.clear();
    app.open(crate::menu::Page::Settings);
    app.menu_key(KeyCode::Enter);
    assert!(!app.settings.updates.disclosed);

    app.updater.offline = false;
    app.initialize_updates();
    assert_eq!(app.updater.panel, Some(Panel::Intro));

    app.update_key(KeyCode::Esc);
    assert!(app.settings.updates.disabled);
    assert!(app.updater.job.is_none());
}

#[test]
fn staging_refuses_modified_bytes_before_any_launcher_runs() {
    let feed = server(TEST_VERSION, CONTENT, SignatureState::Valid);
    let signed = feed.check().unwrap().signed;
    let progress = Progress::default();
    let package = feed.download(&signed, &progress).unwrap();

    let path = package.location.clone();
    std::fs::write(&path, b"tampered").unwrap();

    let error = package.install(true).unwrap_err();
    assert_eq!(error.to_string(), "Package checksum mismatch");
    assert!(!path.exists());
}
