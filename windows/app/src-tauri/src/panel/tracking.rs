//! The native subclass only checks whether a relevant boundary was crossed.
//! It never takes the panel lock, posts work to the UI thread, or waits for
//! an IPC response. The worker sleeps until one event or the next deadline.

use super::{Anchor, Area, Mode, Open, Panel, Screen, State, DRAG_SETTLE, DWELL, HIDE_DELAY};
use crate::platform::{self, Input, MouseListener};
use std::sync::{mpsc, Arc, Mutex};
use std::time::{Duration, Instant};

/// Used only on a failed registration or a non-Windows development build.
const FALLBACK_POLL: Duration = Duration::from_millis(80);

#[derive(Default, PartialEq)]
enum Watch {
    #[default]
    Off,
    Edge(Vec<Screen>),
    Hover(Area),
    Click,
}

impl Watch {
    fn region(&self, x: f64, y: f64) -> Option<usize> {
        match self {
            Self::Edge(screens) => screens.iter().position(|screen| screen.is_trigger(x, y)),
            Self::Hover(area) => area.contains(x, y).then_some(0),
            _ => None,
        }
    }
}

#[derive(Default)]
struct Pending {
    display: bool,
    moved: bool,
    click: Option<(f64, f64)>,
}

#[derive(Default)]
struct InputState {
    watch: Watch,
    region: Option<usize>,
    pending: Pending,
}

pub(super) struct Signals {
    wake: mpsc::SyncSender<()>,
    input: Mutex<InputState>,
}

impl Signals {
    pub(super) fn new() -> (Arc<Self>, mpsc::Receiver<()>) {
        // One outstanding wake is enough, even on a high-polling-rate mouse.
        let (wake, receiver) = mpsc::sync_channel(1);
        (
            Arc::new(Self {
                wake,
                input: Mutex::default(),
            }),
            receiver,
        )
    }

    pub(super) fn wake(&self) {
        let _ = self.wake.try_send(());
    }

    pub(super) fn notify(&self, event: Input) {
        let mut input = self.input.lock().unwrap_or_else(|p| p.into_inner());
        match event {
            Input::DisplayChanged => input.pending.display = true,
            Input::Pointer { x, y, pressed } => {
                let region = input.watch.region(x, y);
                let clicked = pressed && matches!(input.watch, Watch::Hover(_) | Watch::Click);
                if region == input.region && !clicked {
                    return;
                }
                if clicked {
                    input.pending.click = Some((x, y));
                }
                input.pending.moved |= region != input.region;
                input.region = region;
            }
        }
        self.wake();
    }

    fn take(&self) -> Pending {
        let mut input = self.input.lock().unwrap_or_else(|p| p.into_inner());
        std::mem::take(&mut input.pending)
    }

    fn watch(&self, watch: Watch) {
        let mut input = self.input.lock().unwrap_or_else(|p| p.into_inner());
        if input.watch != watch {
            // After a resize the pointer may already be outside the panel.
            // A new edge watch waits for actual motion instead of immediately
            // reopening the pill the user just dismissed.
            input.region = matches!(watch, Watch::Hover(_)).then_some(0);
            if input.region.is_some() {
                input.pending.moved = true;
                self.wake();
            }
            input.watch = watch;
        }
    }
}

impl Panel {
    /// Called once from setup, on the window thread.
    pub fn start_hover_tracking(self: &Arc<Self>) {
        let Some(wake) = self.wake_receiver.lock().unwrap_or_else(|p| p.into_inner()).take() else {
            return;
        };
        let signals = self.signals.clone();
        let listener = self
            .window()
            .and_then(|window| MouseListener::install(&window, move |event| signals.notify(event)));
        let panel = Arc::clone(self);
        std::thread::Builder::new()
            .name("limita-panel".into())
            .spawn(move || {
                let mut listening = false;
                let mut poll = false;
                loop {
                    let (deadline, watching) = panel.step(poll);
                    if listening != watching {
                        let ok = listener.as_ref().is_some_and(|listener| listener.enable(watching));
                        poll = watching && !ok;
                        listening = watching;
                    }
                    let wait = deadline.map(|at| at.saturating_duration_since(Instant::now()));
                    let wait = if poll {
                        Some(wait.unwrap_or(FALLBACK_POLL).min(FALLBACK_POLL))
                    } else {
                        wait
                    };
                    match wait {
                        Some(wait) => {
                            if wake.recv_timeout(wait) == Err(mpsc::RecvTimeoutError::Disconnected) {
                                break;
                            }
                        }
                        None => {
                            if wake.recv().is_err() {
                                break;
                            }
                        }
                    }
                }
            })
            .expect("spawn the panel worker");
    }

    fn step(&self, poll: bool) -> (Option<Instant>, bool) {
        let input = self.signals.take();
        let mut state = self.lock();
        if input.display {
            self.relayout(&mut state);
        }
        let now = Instant::now();
        if state.hide_deadline.is_some_and(|at| at <= now) {
            self.finish_hide(&mut state);
        }
        if state.suspend_at.is_some_and(|at| at <= now) {
            state.suspend_at = None;
            if state.mode == Mode::Hidden {
                if let Some(window) = self.window() {
                    self.power.suspend(&window, true);
                }
            }
        }
        if state.size_deadline.is_some_and(|at| at <= now) {
            state.size_deadline = None;
            let mode = state.mode;
            let fallback = if mode == Mode::Pill {
                (260.0, 34.0)
            } else {
                (880.0, 270.0)
            };
            state.size = Some(state.last_sizes.get(&mode).copied().unwrap_or(fallback));
            self.place(&mut state);
        }
        let pinned = self.floating() && state.mode == Mode::Dashboard;
        let follow = state.hover_driven || (state.mode == Mode::Hidden && self.hover_pill());
        let tick = state.dwell_at.is_some_and(|at| at <= now) || state.leave_at.is_some_and(|at| at <= now);
        let cursor = if poll || (follow && (tick || input.moved)) {
            self.app.cursor_position().ok().map(|pos| (pos.x, pos.y))
        } else {
            None
        };
        let click = input
            .click
            .or_else(|| cursor.filter(|_| poll && platform::mouse_button_down()));
        if let Some((x, y)) = click.filter(|&(x, y)| !pinned && clicked_outside(&state, x, y)) {
            if state.mode == Mode::Dashboard {
                state.outside_down = Some((now, x, y));
            }
            self.close(&mut state);
        } else if let Some((x, y)) = cursor {
            if input.moved && state.mode == Mode::Hidden {
                // A region transition starts a fresh dwell, including when a
                // rapid exit and re-entry coalesced into a single signal.
                state.dwell_at = None;
            }
            self.track_pointer(&mut state, x, y, now);
        } else if tick {
            // A locked workstation may have no readable cursor. Never spin on
            // an expired timer waiting for the input desktop to return.
            state.dwell_at = None;
            state.leave_at = None;
        }
        let save = self.settled_position(&mut state, now);
        let watch = match state.mode {
            Mode::Hidden if self.hover_pill() => Watch::Edge(self.screens(&mut state)),
            Mode::Hidden => Watch::Off,
            Mode::Dashboard if self.floating() => Watch::Off,
            _ if state.hover_driven => state.anchor.zip(state.frame).map_or(Watch::Click, |(anchor, frame)| {
                Watch::Hover(anchor.screen().hover_zone(frame))
            }),
            _ => Watch::Click,
        };
        let watching = watch != Watch::Off;
        self.signals.watch(watch);
        let deadline = state.next_deadline();
        drop(state);
        if let Some(position) = save {
            self.store.set_floating_position(position);
        }
        (deadline, watching)
    }

    fn settled_position(&self, state: &mut State, now: Instant) -> Option<(i32, i32)> {
        let (at, position) = state.save_position?;
        if now < at {
            return None;
        }
        if state.mode == Mode::Dashboard && self.floating() && platform::mouse_button_down() {
            state.save_position = Some((now + DRAG_SETTLE, position));
            return None;
        }
        state.save_position = None;
        if state.mode == Mode::Dashboard && self.floating() && !state.pending_show {
            // Recompute physical size after a cross-DPI drag, even when both
            // monitors happen to have identical logical dimensions.
            self.place(state);
            if let Some(frame) = state.frame {
                return Some((frame.x.round() as i32, frame.y.round() as i32));
            }
        }
        Some(position)
    }

    fn track_pointer(&self, state: &mut State, x: f64, y: f64, now: Instant) {
        match state.mode {
            Mode::Hidden if self.hover_pill() => {
                let trigger = state
                    .screens
                    .iter()
                    .find(|screen| screen.is_trigger(x, y))
                    .copied()
                    .filter(|screen| !platform::foreground_is_fullscreen(screen.frame));
                let Some(screen) = trigger else {
                    state.dwell_at = None;
                    return;
                };
                if now >= *state.dwell_at.get_or_insert(now + DWELL) {
                    self.present(state, Open::Pill, Some(Anchor::Top { screen, x }));
                }
            }
            _ if state.hover_driven => {
                let (Some(anchor), Some(frame)) = (state.anchor, state.frame) else {
                    return;
                };
                if anchor.screen().hover_zone(frame).contains(x, y) {
                    state.leave_at = None;
                } else if now >= *state.leave_at.get_or_insert(now + HIDE_DELAY) {
                    self.close(state);
                }
            }
            _ => {}
        }
    }
}

fn clicked_outside(state: &State, x: f64, y: f64) -> bool {
    state.frame.is_some_and(|frame| !frame.contains(x, y))
        && !state
            .last_tray_icon
            .is_some_and(|icon| icon.inflated(2.0).contains(x, y))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn cursor_noise_does_not_wake_worker_and_clicks_survive_coalescing() {
        let (signals, wake) = Signals::new();
        let cursor = |x, y, pressed| signals.notify(Input::Pointer { x, y, pressed });
        let screen = Screen {
            frame: Area::new(0.0, 0.0, 1920.0, 1080.0),
            work: Area::new(0.0, 0.0, 1920.0, 1040.0),
            scale: 1.0,
        };
        signals.watch(Watch::Edge(vec![screen]));
        for x in 0..1920 {
            cursor(x as f64, 20.0, false);
        }
        assert!(wake.try_recv().is_err());
        cursor(900.0, 0.0, false);
        assert!(wake.try_recv().is_ok());
        cursor(940.0, 0.0, false);
        assert!(wake.try_recv().is_err());
        cursor(940.0, 1.0, false);
        signals.watch(Watch::Click);
        cursor(400.0, 241.0, true);
        signals.notify(Input::DisplayChanged);
        assert_eq!(wake.try_iter().count(), 1);
        let pending = signals.take();
        assert_eq!(pending.click, Some((400.0, 241.0)));
        assert!(pending.display && pending.moved);
    }

    #[test]
    fn click_outside_excludes_panel_and_tray() {
        let state = State {
            frame: Some(Area::new(100.0, 100.0, 500.0, 200.0)),
            last_tray_icon: Some(Area::new(640.0, 320.0, 30.0, 30.0)),
            ..State::default()
        };
        assert!(!clicked_outside(&state, 300.0, 180.0));
        assert!(!clicked_outside(&state, 650.0, 340.0));
        assert!(clicked_outside(&state, 603.0, 303.0));
    }
}
