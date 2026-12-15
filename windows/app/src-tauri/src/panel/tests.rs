use super::*;

fn monitor() -> Screen {
    Screen {
        frame: Area::new(-1920.0, -180.0, 1920.0, 1080.0),
        work: Area::new(-1920.0, -180.0, 1920.0, 1020.0),
        scale: 1.5,
    }
}

fn anchor() -> Anchor {
    Anchor::Top {
        screen: monitor(),
        x: -960.0,
    }
}

#[test]
fn cold_open_waits_for_ready_before_starting_the_size_fallback() {
    let now = Instant::now();
    let mut state = State::default();
    state.open(Open::Explicit, anchor(), now);
    assert_eq!(state.next_deadline(), None);
    let ready = now + Duration::from_secs(2);
    state.ready(ready);
    assert_eq!(state.next_deadline(), Some(ready + SIZE_TIMEOUT));
    let payload = serde_json::to_value(Panel::mode_payload(&state)).unwrap();
    assert_eq!(payload["workWidth"], 1280.0);
    assert_eq!(payload["workHeight"], 680.0);
    assert_eq!(payload["takesFocus"], true);
    assert_eq!(payload["mode"], "dashboard");
    assert_eq!(payload["revision"], 1);
}

#[test]
fn hover_and_login_are_passive_but_shortcut_focus_survives_pinning() {
    let now = Instant::now();
    let mut state = State::default();
    for kind in [Open::Pill, Open::Expand] {
        state.open(kind, anchor(), now);
        assert!(state.hover_driven);
        assert!(!state.takes_focus);
    }
    let pin = Anchor::Pinned {
        screen: monitor(),
        x: -500.0,
        y: 120.0,
    };
    state.pinned = Some((-500.0, 120.0));
    state.open(Open::Passive, pin, now);
    assert!(!state.takes_focus && !state.hover_driven);
    state.close(now);
    state.open(Open::Explicit, pin, now);
    assert!(state.takes_focus && !state.hover_driven);
    state.close(now);
    assert_eq!(state.pinned, Some((-500.0, 120.0)));
}

#[test]
fn stale_layout_and_fade_acknowledgements_cannot_mutate_a_new_presentation() {
    let now = Instant::now();
    let mut state = State::default();
    state.ready(now);
    assert_eq!(state.next_deadline(), Some(now + Duration::from_secs(60)));
    state.open(Open::Pill, anchor(), now);
    assert!(state.suspend_at.is_none());
    let pill = state.revision;
    state.open(Open::Expand, anchor(), now);
    let dashboard = state.revision;
    assert!(!state.accept_size(160.0, 34.0, pill));
    assert!(!state.accept_size(f64::NAN, 1.0, dashboard));
    assert!(!state.accept_size(0.0, 1.0, dashboard));
    assert!(state.accept_size(400.3, 188.1, dashboard));
    assert_eq!(state.size, Some((401.0, 189.0)));
    state.close(now);
    let closing = state.revision;
    assert!(!state.accept_size(401.0, 200.0, dashboard));
    assert!(state.accepts_hide(closing));
    assert_eq!(state.next_deadline(), Some(now + HIDE_TIMEOUT));
    state.open(Open::Explicit, anchor(), now);
    assert!(!state.accepts_hide(closing));
    assert!(state.hide_deadline.is_none());
    assert_eq!(state.next_deadline(), Some(now + SIZE_TIMEOUT));
}

#[test]
fn dpi_scaling_and_removed_displays_use_the_nearest_available_screen() {
    let frame = anchor().frame((400.0, 150.0));
    assert_eq!((frame.width, frame.height), (600.0, 225.0));
    assert_eq!(frame.x, -1260.0);
    let primary = Screen {
        frame: Area::new(0.0, 0.0, 1440.0, 900.0),
        work: Area::new(0.0, 0.0, 1440.0, 855.0),
        scale: 1.0,
    };
    assert_eq!(screen_containing(&[monitor(), primary], 0.0, 100.0), Some(primary));
    let screen = screen_containing(&[primary], -900.0, 120.0).unwrap();
    let frame = Anchor::Pinned {
        screen,
        x: -900.0,
        y: 120.0,
    }
    .frame((400.0, 150.0));
    assert_eq!(frame, Area::new(0.0, 120.0, 400.0, 150.0));
}

#[test]
fn tray_release_consumes_only_a_matching_recent_dismissal() {
    let now = Instant::now();
    let icon = Area::new(900.0, 700.0, 24.0, 24.0);
    let mut state = State {
        outside_down: Some((now, 912.0, 712.0)),
        ..State::default()
    };
    assert!(state.closed_by_tray(icon, now + Duration::from_millis(100)));
    assert!(!state.closed_by_tray(icon, now + Duration::from_millis(150)));
    state.outside_down = Some((now, 500.0, 700.0));
    assert!(!state.closed_by_tray(icon, now));
    state.outside_down = Some((now, 912.0, 712.0));
    assert!(!state.closed_by_tray(icon, now + Duration::from_secs(2)));
}

/// Repeatable on CI without a desktop. The timings cover native state,
/// geometry and message encoding only. No Win32, IPC round-trip or browser
/// painting is simulated. Print samples for comparison, never gate CI on them.
#[test]
fn native_panel_500_cycles() {
    const CYCLES: usize = 500;
    let mut state = State::default();
    state.ready(Instant::now());
    let mut openings = Vec::with_capacity(CYCLES);
    let mut closings = Vec::with_capacity(CYCLES);
    for i in 0..CYCLES {
        let (kind, width, height) = match i % 4 {
            0 => (Open::Pill, 270.0, 34.0),
            1 => (Open::Expand, 600.0, 455.0),
            2 => (Open::Explicit, 980.0, 910.0),
            _ => (Open::Passive, 350.0, 245.0),
        };
        let start = Instant::now();
        state.open(kind, anchor(), start);
        let payload = Panel::mode_payload(&state);
        std::hint::black_box(serde_json::to_vec(&payload).unwrap());
        assert!(state.accept_size(width, height, payload.revision));
        let frame = state.anchor.unwrap().frame(state.size.unwrap());
        assert!(state.placed(frame));
        openings.push(start.elapsed());
        assert!(frame.bottom() <= monitor().work.bottom());
        assert_eq!(state.next_deadline(), None);

        let start = Instant::now();
        state.close(start);
        let hidden = Panel::mode_payload(&state);
        std::hint::black_box(serde_json::to_vec(&hidden).unwrap());
        assert!(state.accepts_hide(hidden.revision));
        state.finish_hide(start);
        closings.push(start.elapsed());
        assert!(!state.accept_size(width, height, payload.revision));
        assert!(!state.accepts_hide(hidden.revision));
        assert_eq!(state.next_deadline(), Some(start + SUSPEND_DELAY));
        assert!(state.frame.is_none() && state.anchor.is_none());
    }
    assert_eq!(state.last_sizes.len(), 2);
    assert_eq!(state.revision, 2 * CYCLES as u64);
    for (name, mut samples) in [("open", openings), ("close", closings)] {
        samples.sort_unstable();
        eprintln!(
            "native panel {name} ({CYCLES} cycles, no IPC or painting): p50 {:?}, p95 {:?}, max {:?}",
            samples[CYCLES / 2 - 1],
            samples[CYCLES * 95 / 100 - 1],
            samples[CYCLES - 1]
        );
    }
}
