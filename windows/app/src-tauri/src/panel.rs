//! One native window for the hover pill and the dashboard. Window operations
//! run off the UI thread, which only delivers input notifications. The page
//! measures each presentation at its target monitor's logical work-area size.

#[cfg(all(feature = "panel-bench", windows))]
mod bench;
#[cfg(test)]
mod tests;
mod tracking;

use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{mpsc, Arc, Mutex, MutexGuard};
use std::time::{Duration, Instant};

use limita_core::store::Store;
use serde::Serialize;
use tauri::{AppHandle, Emitter, Manager, PhysicalPosition, PhysicalSize, WebviewWindow};

use crate::placement::{Area, Screen};
use crate::platform::{self, PreviousFocus, WebviewPower};
use tracking::Signals;

pub const WINDOW: &str = "panel";

const DWELL: Duration = Duration::from_millis(300);
const HIDE_DELAY: Duration = Duration::from_millis(700);
/// A tray click right after a blur-hide is the click that caused the blur.
const BLUR_GRACE: Duration = Duration::from_millis(400);
const SIZE_TIMEOUT: Duration = Duration::from_millis(500);
/// Allow the 150 ms fade to finish, even if a busy page misses a frame.
const HIDE_TIMEOUT: Duration = Duration::from_millis(350);
const SUSPEND_DELAY: Duration = Duration::from_secs(60);
const DRAG_SETTLE: Duration = Duration::from_millis(250);

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash, Serialize)]
#[serde(rename_all = "camelCase")]
pub enum Mode {
    #[default]
    Hidden,
    Pill,
    Dashboard,
}

/// Focus is determined by how the panel opened, independently of whether it
/// is pinned or dismisses on mouse leave.
#[derive(Clone, Copy, PartialEq, Eq)]
enum Open {
    Pill,
    Expand,
    Explicit,
    Passive,
}

#[derive(Clone, Copy, Debug)]
enum Anchor {
    /// Hanging from the top edge of `screen`, centred on `x`.
    Top { screen: Screen, x: f64 },
    /// Next to the tray icon.
    Tray { screen: Screen, icon: Area },
    /// The floating dashboard, its top-left corner at `x`, `y`.
    Pinned { screen: Screen, x: f64, y: f64 },
}

impl Anchor {
    fn screen(&self) -> Screen {
        match self {
            Anchor::Top { screen, .. } | Anchor::Tray { screen, .. } | Anchor::Pinned { screen, .. } => *screen,
        }
    }

    fn frame(&self, logical: (f64, f64)) -> Area {
        let scale = self.screen().scale;
        let size = ((logical.0 * scale).round(), (logical.1 * scale).round());
        match self {
            Anchor::Top { screen, x } => screen.below_top(size, *x),
            Anchor::Tray { screen, icon } => screen.beside_tray(size, *icon),
            Anchor::Pinned { screen, x, y } => screen.pinned(size, (*x, *y)),
        }
    }
}

#[derive(Default)]
struct State {
    mode: Mode,
    hover_driven: bool,
    takes_focus: bool,
    previous_focus: Option<PreviousFocus>,
    anchor: Option<Anchor>,
    /// Changes on every open, close or monitor change. A late IPC response
    /// must never move, reveal or dismiss a different presentation.
    revision: u64,
    ready: bool,
    size: Option<(f64, f64)>,
    frame: Option<Area>,
    pending_show: bool,
    size_deadline: Option<Instant>,
    hide_deadline: Option<Instant>,
    suspend_at: Option<Instant>,
    last_sizes: std::collections::HashMap<Mode, (f64, f64)>,
    dwell_at: Option<Instant>,
    leave_at: Option<Instant>,
    blur_hidden_at: Option<Instant>,
    /// Mouse-down may dismiss the panel before a first tray click reports
    /// its icon rectangle on mouse-up.
    outside_down: Option<(Instant, f64, f64)>,
    last_tray_icon: Option<Area>,
    pinned: Option<(f64, f64)>,
    save_position: Option<(Instant, (i32, i32))>,
    screens: Vec<Screen>,
    #[cfg(all(feature = "panel-bench", windows))]
    benchmark: Option<bench::Probe>,
}

impl State {
    fn ready(&mut self, now: Instant) {
        if self.ready {
            return;
        }
        self.ready = true;
        if self.pending_show {
            self.size_deadline = Some(now + SIZE_TIMEOUT);
        } else if self.mode == Mode::Hidden && self.hide_deadline.is_none() {
            self.suspend_at = Some(now + SUSPEND_DELAY);
        }
    }

    fn open(&mut self, how: Open, anchor: Anchor, now: Instant) {
        self.mode = if how == Open::Pill { Mode::Pill } else { Mode::Dashboard };
        self.takes_focus = how == Open::Explicit;
        self.hover_driven = matches!(how, Open::Pill | Open::Expand);
        self.anchor = Some(anchor);
        self.pending_show = true;
        self.size = None;
        self.hide_deadline = None;
        self.suspend_at = None;
        self.dwell_at = None;
        self.leave_at = None;
        self.outside_down = None;
        self.blur_hidden_at = None;
        self.revision += 1;
        self.size_deadline = self.ready.then_some(now + SIZE_TIMEOUT);
    }

    fn close(&mut self, now: Instant) {
        self.revision += 1;
        self.mode = Mode::Hidden;
        self.pending_show = false;
        self.hover_driven = false;
        self.takes_focus = false;
        self.frame = None;
        self.anchor = None;
        self.dwell_at = None;
        self.leave_at = None;
        self.size_deadline = None;
        self.hide_deadline = Some(now + HIDE_TIMEOUT);
    }

    fn accept_size(&mut self, width: f64, height: f64, revision: u64) -> bool {
        if self.mode == Mode::Hidden
            || self.revision != revision
            || !width.is_finite()
            || !height.is_finite()
            || width <= 0.0
            || height <= 0.0
        {
            return false;
        }
        let size = (width.ceil(), height.ceil());
        #[cfg(all(feature = "panel-bench", windows))]
        if let Some(probe) = &mut self.benchmark {
            probe.measured = revision;
        }
        self.size = Some(size);
        self.last_sizes.insert(self.mode, size);
        true
    }

    fn accepts_hide(&self, revision: u64) -> bool {
        self.revision == revision && self.mode == Mode::Hidden && self.hide_deadline.is_some()
    }

    fn placed(&mut self, frame: Area) -> bool {
        #[cfg(all(feature = "panel-bench", windows))]
        if let Some(probe) = &mut self.benchmark {
            if self.pending_show && probe.measured != self.revision {
                probe.size_fallbacks += 1;
            }
        }
        self.frame = Some(frame);
        self.size_deadline = None;
        std::mem::take(&mut self.pending_show)
    }

    fn finish_hide(&mut self, now: Instant) {
        self.hide_deadline = None;
        self.suspend_at = Some(now + SUSPEND_DELAY);
    }

    fn closed_by_tray(&mut self, icon: Area, now: Instant) -> bool {
        let blur = self.blur_hidden_at.take();
        let down = self.outside_down.take();
        blur.is_some_and(|at| now.saturating_duration_since(at) < BLUR_GRACE)
            || down.is_some_and(|(at, x, y)| {
                now.saturating_duration_since(at) < BLUR_GRACE && icon.inflated(2.0).contains(x, y)
            })
    }

    fn next_deadline(&self) -> Option<Instant> {
        [
            self.size_deadline,
            self.hide_deadline,
            self.suspend_at,
            self.dwell_at,
            self.leave_at,
            self.save_position.map(|(at, _)| at),
        ]
        .into_iter()
        .flatten()
        .min()
    }
}

pub struct Panel {
    app: AppHandle,
    store: Store,
    state: Mutex<State>,
    hover_pill: AtomicBool,
    floating: AtomicBool,
    power: WebviewPower,
    signals: Arc<Signals>,
    wake_receiver: Mutex<Option<mpsc::Receiver<()>>>,
}

#[derive(Clone, Serialize)]
pub struct HoverPayload {
    pub enabled: bool,
}

#[derive(Clone, Serialize)]
pub struct FloatingPayload {
    pub enabled: bool,
}

#[derive(Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ModePayload {
    pub mode: Mode,
    pub work_width: Option<f64>,
    pub work_height: Option<f64>,
    pub revision: u64,
    pub takes_focus: bool,
}

impl Panel {
    pub fn new(app: AppHandle, store: Store) -> Arc<Self> {
        let (signals, wake_receiver) = Signals::new();
        let pinned = store.floating_position().map(|(x, y)| (f64::from(x), f64::from(y)));
        Arc::new(Self {
            hover_pill: AtomicBool::new(store.hover_pill()),
            floating: AtomicBool::new(store.floating()),
            power: WebviewPower::default(),
            signals,
            wake_receiver: Mutex::new(Some(wake_receiver)),
            app,
            store,
            state: Mutex::new(State {
                pinned,
                ..State::default()
            }),
        })
    }

    fn lock(&self) -> MutexGuard<'_, State> {
        self.state.lock().unwrap_or_else(|poisoned| poisoned.into_inner())
    }

    fn window(&self) -> Option<WebviewWindow> {
        self.app.get_webview_window(WINDOW)
    }

    pub fn mode(&self) -> Mode {
        self.lock().mode
    }

    pub fn presentation(&self) -> ModePayload {
        Self::mode_payload(&self.lock())
    }

    /// The page has installed all listeners. A launch requested before this
    /// point is delivered through current(), without ever showing a blank HWND.
    pub fn ready(&self) {
        self.lock().ready(Instant::now());
        self.signals.wake();
    }

    fn mode_payload(state: &State) -> ModePayload {
        let target = state.anchor.map(|anchor| anchor.screen());
        ModePayload {
            mode: state.mode,
            work_width: target.map(|screen| screen.work.width / screen.scale),
            work_height: target.map(|screen| screen.work.height / screen.scale),
            revision: state.revision,
            takes_focus: state.takes_focus,
        }
    }

    fn send_presentation(&self, state: &State) {
        if state.ready {
            let _ = self.app.emit_to(WINDOW, "panel-mode", Self::mode_payload(state));
        }
        self.signals.wake();
    }

    pub fn hover_pill(&self) -> bool {
        self.hover_pill.load(Ordering::Relaxed)
    }

    /// Turns the hover pill on or off, and remembers the choice.
    pub fn set_hover_pill(&self, enabled: bool) {
        if self.hover_pill.swap(enabled, Ordering::Relaxed) == enabled {
            return;
        }
        self.store.set_hover_pill(enabled);
        if !enabled {
            let mut state = self.lock();
            if state.mode == Mode::Pill {
                self.close(&mut state);
            }
            state.dwell_at = None;
        }
        self.signals.wake();
        if self.mode() != Mode::Hidden {
            let _ = self.app.emit_to(WINDOW, "hover-pill", HoverPayload { enabled });
        }
        crate::settings_window::changed(&self.app);
    }

    pub fn toggle_hover_pill(&self) {
        self.set_hover_pill(!self.hover_pill());
    }

    pub fn floating(&self) -> bool {
        self.floating.load(Ordering::Relaxed)
    }

    /// Pins the dashboard as a floating window, or returns it to the tray, and remembers
    /// the choice. Turning it on opens the dashboard; turning it off closes it.
    pub fn set_floating(&self, enabled: bool) {
        if self.floating.swap(enabled, Ordering::Relaxed) == enabled {
            return;
        }
        self.store.set_floating(enabled);
        {
            let mut state = self.lock();
            if enabled {
                if state.mode == Mode::Dashboard && state.pinned.is_none() {
                    // Stays where it is open now until it is dragged.
                    state.pinned = state.frame.map(|frame| (frame.x, frame.y));
                }
                let anchor = self
                    .pinned_anchor(&mut state)
                    .or_else(|| self.top_of_cursor_screen(&mut state));
                let how = if state.takes_focus {
                    Open::Explicit
                } else {
                    Open::Passive
                };
                self.present(&mut state, how, anchor);
            } else {
                self.close(&mut state);
            }
        }
        if self.mode() != Mode::Hidden {
            let _ = self.app.emit_to(WINDOW, "floating", FloatingPayload { enabled });
        }
        crate::settings_window::changed(&self.app);
    }

    pub fn toggle_floating(&self) {
        self.set_floating(!self.floating());
    }

    /// The floating dashboard's place, once it has one.
    fn pinned_anchor(&self, state: &mut State) -> Option<Anchor> {
        if !self.floating() {
            return None;
        }
        let (x, y) = state.pinned?;
        screen_containing(&self.screens(state), x, y).map(|screen| Anchor::Pinned { screen, x, y })
    }

    /// Centred at the top of the screen the cursor is on.
    fn top_of_cursor_screen(&self, state: &mut State) -> Option<Anchor> {
        let screens = self.screens(state);
        let cursor = self.app.cursor_position().ok();
        let screen = cursor
            .and_then(|c| screen_containing(&screens, c.x, c.y))
            .or_else(|| screens.first().copied())?;
        Some(Anchor::Top {
            screen,
            x: screen.frame.x + screen.frame.width / 2.0,
        })
    }

    /// Tauri coalesces moves on its worker. No disk I/O is performed during
    /// the drag and a programmatic placement is not treated as user input.
    pub fn moved(&self, x: i32, y: i32) {
        let mut state = self.lock();
        #[cfg(all(feature = "panel-bench", windows))]
        if state.benchmark.is_some() {
            // Never save a synthetic display's coordinates or clamp them to a real one.
            return;
        }
        if !self.floating() || state.mode != Mode::Dashboard || state.pending_show {
            return;
        }
        let Some(frame) = state.frame else { return };
        let (x, y) = (f64::from(x), f64::from(y));
        if frame.x.round() == x && frame.y.round() == y {
            return;
        }
        state.frame = Some(Area::new(x, y, frame.width, frame.height));
        state.pinned = Some((x, y));
        state.save_position = Some((Instant::now() + DRAG_SETTLE, (x as i32, y as i32)));
        if let Some(screen) = screen_containing(&self.screens(&mut state), x, y) {
            let previous = state.anchor.map(|anchor| anchor.screen());
            state.anchor = Some(Anchor::Pinned { screen, x, y });
            if previous != Some(screen) {
                state.revision += 1;
                self.send_presentation(&state);
            }
        }
        self.signals.wake();
    }

    pub fn center_floating(&self) {
        let mut state = self.lock();
        if !self.floating() || state.mode != Mode::Dashboard {
            return;
        }
        let (Some(anchor), Some(frame)) = (state.anchor, state.frame) else {
            return;
        };
        let screen = anchor.screen();
        let Area { x, y, .. } = screen.centered((frame.width, frame.height));
        state.anchor = Some(Anchor::Pinned { screen, x, y });
        state.pinned = Some((x, y));
        state.save_position = Some((Instant::now(), (x as i32, y as i32)));
        self.place(&mut state);
        self.signals.wake();
    }

    /// Drags the floating dashboard by its header. The ordinary one stays put.
    pub fn start_drag(&self) {
        if self.floating() && self.mode() == Mode::Dashboard {
            if let Some(window) = self.window() {
                let _ = window.start_dragging();
            }
        }
    }

    /// A tray click toggles even a dashboard expanded from the hover pill.
    pub fn toggle_from_tray(&self, icon: Area) {
        let mut state = self.lock();
        state.last_tray_icon = Some(icon);
        if state.mode == Mode::Dashboard {
            self.close(&mut state);
            return;
        }
        if state.closed_by_tray(icon, Instant::now()) {
            return;
        }
        let anchor = self.pinned_anchor(&mut state).or_else(|| {
            screen_containing(
                &self.screens(&mut state),
                icon.x + icon.width / 2.0,
                icon.y + icon.height / 2.0,
            )
            .map(|screen| Anchor::Tray { screen, icon })
        });
        self.present(&mut state, Open::Explicit, anchor);
    }

    /// Show Limits, a manual launch or a notification.
    pub fn show_dashboard(&self) {
        let mut state = self.lock();
        let anchor = self
            .pinned_anchor(&mut state)
            .or_else(|| {
                let screens = self.screens(&mut state);
                let icon = state.last_tray_icon?;
                screen_containing(&screens, icon.x + icon.width / 2.0, icon.y + icon.height / 2.0)
                    .map(|screen| Anchor::Tray { screen, icon })
            })
            .or_else(|| self.top_of_cursor_screen(&mut state));
        self.present(&mut state, Open::Explicit, anchor);
    }

    /// Restoring a pin at sign-in never activates Limita.
    pub fn show_on_login(&self) {
        let mut state = self.lock();
        if !self.floating() || state.mode != Mode::Hidden {
            return;
        }
        let anchor = self
            .pinned_anchor(&mut state)
            .or_else(|| self.top_of_cursor_screen(&mut state));
        self.present(&mut state, Open::Passive, anchor);
    }

    pub fn toggle_from_shortcut(&self) {
        let mut state = self.lock();
        if state.mode != Mode::Hidden {
            self.close(&mut state);
            return;
        }
        let anchor = self
            .pinned_anchor(&mut state)
            .or_else(|| self.top_of_cursor_screen(&mut state));
        self.present(&mut state, Open::Explicit, anchor);
    }

    pub fn expand(&self) {
        let mut state = self.lock();
        if state.mode == Mode::Pill {
            let how = if self.floating() { Open::Passive } else { Open::Expand };
            let anchor = self.pinned_anchor(&mut state).or(state.anchor);
            self.present(&mut state, how, anchor);
        }
    }

    pub fn hide(&self) {
        self.close(&mut self.lock());
    }

    /// A blur from an earlier presentation may have been queued during a fast
    /// close/reopen. Ignore it if focus is back or a new show is pending.
    pub fn blurred(&self) {
        let mut state = self.lock();
        if state.mode == Mode::Dashboard
            && state.takes_focus
            && !self.floating()
            && !state.pending_show
            && !self.window().is_some_and(|window| window.is_focused().unwrap_or(false))
        {
            state.blur_hidden_at = Some(Instant::now());
            self.close(&mut state);
        }
    }

    pub fn resized(&self, width: f64, height: f64, revision: u64) {
        let mut state = self.lock();
        if state.accept_size(width, height, revision) {
            // While crossing monitors, wait until the user lets go to clamp
            // the new size. Clamping now would fight the native move loop.
            if state.pending_show || state.save_position.is_none() {
                self.place(&mut state);
            }
            self.signals.wake();
        }
    }

    /// Acknowledge the fade, including when reduced motion skips it entirely.
    pub fn hidden(&self, revision: u64) {
        let mut state = self.lock();
        if state.accepts_hide(revision) {
            #[cfg(all(feature = "panel-bench", windows))]
            if let Some(probe) = &mut state.benchmark {
                probe.acknowledged_hide = revision;
            }
            self.finish_hide(&mut state);
            self.signals.wake();
        }
    }

    /// Safe from the UI thread, including during a synchronous DPI change.
    pub fn display_changed(&self) {
        self.signals.notify(platform::Input::DisplayChanged);
    }

    fn relayout(&self, state: &mut State) {
        #[cfg(all(feature = "panel-bench", windows))]
        if state.benchmark.is_some() {
            return;
        }
        let old = std::mem::take(&mut state.screens);
        let screens = self.screens(state);
        if screens.is_empty() {
            state.screens = old;
            return;
        }
        if screens == old {
            return;
        }
        state.last_tray_icon = None;
        state.dwell_at = None;
        let Some(anchor) = state.anchor else { return };
        let screen = anchor.screen();
        let target = match anchor {
            Anchor::Pinned { x, y, .. } => {
                screen_containing(&screens, x, y).map(|screen| Anchor::Pinned { screen, x, y })
            }
            Anchor::Tray { icon, .. } => {
                screen_containing(&screens, icon.x, icon.y).map(|screen| Anchor::Tray { screen, icon })
            }
            Anchor::Top { x, .. } => {
                screen_containing(&screens, x, screen.frame.y).map(|screen| Anchor::Top { screen, x })
            }
        };
        // A hover panel belongs to its original screen, unlike a pin.
        if state.hover_driven && !screens.contains(&screen) {
            self.close(state);
            return;
        }
        state.anchor = target;
        state.revision += 1;
        if state.size.is_some() && state.save_position.is_none() {
            self.place(state);
        }
        self.send_presentation(state);
    }

    fn present(&self, state: &mut State, how: Open, anchor: Option<Anchor>) {
        #[cfg(all(feature = "panel-bench", windows))]
        if state.benchmark.is_some() && how != Open::Passive {
            return;
        }
        let (Some(anchor), Some(window)) = (anchor, self.window()) else {
            return;
        };
        self.power.suspend(&window, false);
        if how == Open::Explicit {
            if let Some(previous) = PreviousFocus::capture(&window) {
                state.previous_focus = Some(previous);
            }
        } else {
            state.previous_focus = None;
        }
        state.open(how, anchor, Instant::now());
        self.send_presentation(state);
        self.store.refresh_if_older(15.0);
    }

    fn close(&self, state: &mut State) {
        if state.mode == Mode::Hidden {
            return;
        }
        state.close(Instant::now());
        self.send_presentation(state);
        self.store.dismiss_setup_message();
    }

    fn finish_hide(&self, state: &mut State) {
        if let Some(window) = self.window() {
            if let Some(previous) = state.previous_focus.take() {
                previous.restore(&window);
            }
            platform::hide(&window);
        }
        state.finish_hide(Instant::now());
    }

    fn place(&self, state: &mut State) {
        let (Some(anchor), Some(size), Some(window)) = (state.anchor, state.size, self.window()) else {
            return;
        };
        let frame = anchor.frame(size);
        if !state.pending_show && state.frame == Some(frame) {
            return;
        }
        let show = state.placed(frame);
        if self.floating() && state.mode == Mode::Dashboard && !state.hover_driven {
            let (x, y) = (frame.x, frame.y);
            state.pinned = Some((x, y));
            state.anchor = Some(Anchor::Pinned {
                screen: anchor.screen(),
                x,
                y,
            });
        }
        // A move across a DPI boundary can itself resize the window.
        let _ = window.set_position(PhysicalPosition::new(frame.x.round() as i32, frame.y.round() as i32));
        let _ = window.set_size(PhysicalSize::new(frame.width as u32, frame.height as u32));
        if show {
            platform::show(&window, state.takes_focus);
        }
    }

    fn screens(&self, state: &mut State) -> Vec<Screen> {
        if state.screens.is_empty() {
            if let Ok(monitors) = self.app.available_monitors() {
                state.screens = monitors
                    .iter()
                    .map(|monitor| {
                        let (position, size, work) = (monitor.position(), monitor.size(), monitor.work_area());
                        Screen {
                            frame: Area::new(
                                position.x as f64,
                                position.y as f64,
                                size.width as f64,
                                size.height as f64,
                            ),
                            work: Area::new(
                                work.position.x as f64,
                                work.position.y as f64,
                                work.size.width as f64,
                                work.size.height as f64,
                            ),
                            scale: monitor.scale_factor(),
                        }
                    })
                    .collect();
            }
        }
        state.screens.clone()
    }
}

fn screen_containing(screens: &[Screen], x: f64, y: f64) -> Option<Screen> {
    screens
        .iter()
        .find(|screen| screen.frame.contains(x, y))
        .or_else(|| {
            // A tray rect can sit a pixel outside; take the nearest screen.
            screens
                .iter()
                .min_by(|a, b| distance(&a.frame, x, y).total_cmp(&distance(&b.frame, x, y)))
        })
        .copied()
}

fn distance(area: &Area, x: f64, y: f64) -> f64 {
    let dx = (area.x - x).max(0.0).max(x - area.right());
    let dy = (area.y - y).max(0.0).max(y - area.bottom());
    dx.hypot(dy)
}
