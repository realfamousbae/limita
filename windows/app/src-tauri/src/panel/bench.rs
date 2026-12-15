//! Opt-in, demo-only WebView2 stress test. Measures real IPC and native
//! visibility, not first paint. The synthetic monitor stays outside the
//! desktop even during the WebView's intrinsic size changes.

use super::{Anchor, Area, Mode, Open, Panel, PhysicalPosition, Screen};
use serde_json::{json, Value};
use std::sync::{mpsc, Arc};
use std::thread;
use std::time::{Duration, Instant};
use windows_sys::Win32::{
    Foundation::{HWND, RECT},
    UI::WindowsAndMessaging::{
        GetForegroundWindow, GetSystemMetrics, GetWindowRect, IsWindowVisible, SM_CXVIRTUALSCREEN, SM_XVIRTUALSCREEN,
    },
};

const CYCLES: usize = 500;
const READY: Duration = Duration::from_secs(20);
const PHASE: Duration = Duration::from_secs(3);

#[derive(Default)]
pub(super) struct Probe {
    pub measured: u64,
    pub acknowledged_hide: u64,
    pub size_fallbacks: usize,
}

struct Sample {
    open: Duration,
    hide: Duration,
    size_fallbacks: usize,
    hide_fallback: bool,
}

impl Panel {
    pub fn start_benchmark(self: &Arc<Self>) {
        let panel = Arc::clone(self);
        // Even a blocked Tauri call must not prevent writing an error report.
        // The supervisor never touches the panel lock or the HWND.
        thread::spawn(move || {
            let (send, receive) = mpsc::channel();
            let worker = Arc::clone(&panel);
            thread::spawn(move || {
                if let Err(error) = worker.measure(&send) {
                    let _ = send.send(Err(error));
                }
            });
            let mut report = Report::default();
            let result = report.collect(receive);
            let status = if result.is_ok() { "ok" } else { "error" };
            let saved = report.save(status, result.as_ref().err().map(String::as_str));
            panel.app.exit(i32::from(result.is_err() || saved.is_err()));
        });
    }

    fn measure(&self, send: &mpsc::Sender<Result<Sample, String>>) -> Result<(), String> {
        if self.hover_pill() || !self.floating() {
            return Err("Demo settings must specify hoverPill=false and floating=true".into());
        }
        let window = self.window().ok_or("Panel window not created")?;
        let hwnd = window.hwnd().map_err(|error| error.to_string())?.0;
        wait_for(READY, "panel_ready", || Ok(self.lock().ready))?;
        let anchor = {
            let mut state = self.lock();
            if state.mode != Mode::Hidden || visible(hwnd) {
                return Err("Panel was already visible".into());
            }
            let rightmost = self
                .screens(&mut state)
                .into_iter()
                .max_by(|a, b| a.frame.right().total_cmp(&b.frame.right()))
                .ok_or("Monitor list empty")?;
            let x = rightmost.frame.right().max(desktop_right()) + 4096.0;
            let y = rightmost.work.y;
            let scale = rightmost.scale;
            let work = Area::new(x, y, 1440.0 * scale, 900.0 * scale);
            let screen = Screen {
                frame: work,
                work,
                scale,
            };
            state.benchmark = Some(Probe::default());
            Anchor::Pinned { screen, x, y }
        };
        // Park and verify the hidden HWND before requesting any presentation.
        let work = anchor.screen().work;
        window
            .set_position(PhysicalPosition::new(work.x as i32, work.y as i32))
            .map_err(|error| error.to_string())?;
        wait_for(PHASE, "offscreen placement", || Ok(!visible(hwnd) && offscreen(hwnd)))?;

        for _ in 0..CYCLES {
            if !offscreen(hwnd) || visible(hwnd) {
                return Err("Expected a hidden offscreen window before opening".into());
            }
            let start = Instant::now();
            let revision = {
                let mut state = self.lock();
                self.present(&mut state, Open::Passive, Some(anchor));
                state.revision
            };
            wait_for(PHASE, "panel_resized and visible HWND", || {
                let state = self.lock();
                if state.revision != revision || state.mode != Mode::Dashboard || state.takes_focus {
                    return Err("Unexpected presentation while opening".into());
                }
                if !offscreen(hwnd) || unsafe { GetForegroundWindow() == hwnd } {
                    return Err("Panel moved onto a display or gained focus".into());
                }
                Ok(visible(hwnd)
                    && !state.pending_show
                    && state.last_sizes.contains_key(&Mode::Dashboard)
                    && state.benchmark.as_ref().is_some_and(|probe| probe.measured == revision))
            })?;
            let open = start.elapsed();
            let start = Instant::now();
            self.hide();
            wait_for(PHASE, "panel_hidden and hidden HWND", || {
                let state = self.lock();
                if state.revision != revision + 1 || state.mode != Mode::Hidden {
                    return Err("Unexpected presentation while closing".into());
                }
                Ok(state.hide_deadline.is_none() && !visible(hwnd))
            })?;
            let hide = start.elapsed();
            let state = self.lock();
            let probe = state.benchmark.as_ref().ok_or("Panel probe removed")?;
            send.send(Ok(Sample {
                open,
                hide,
                size_fallbacks: probe.size_fallbacks,
                hide_fallback: probe.acknowledged_hide != revision + 1,
            }))
            .map_err(|_| "Benchmark supervisor stopped")?;
        }
        Ok(())
    }
}

fn visible(hwnd: HWND) -> bool {
    unsafe { IsWindowVisible(hwnd) != 0 }
}

fn desktop_right() -> f64 {
    unsafe { f64::from(GetSystemMetrics(SM_XVIRTUALSCREEN)) + f64::from(GetSystemMetrics(SM_CXVIRTUALSCREEN)) }
}

fn offscreen(hwnd: HWND) -> bool {
    let mut bounds = RECT {
        left: 0,
        top: 0,
        right: 0,
        bottom: 0,
    };
    unsafe { GetWindowRect(hwnd, &mut bounds) != 0 && f64::from(bounds.left) > desktop_right() }
}

fn wait_for(timeout: Duration, phase: &str, mut check: impl FnMut() -> Result<bool, String>) -> Result<(), String> {
    let deadline = Instant::now() + timeout;
    while Instant::now() < deadline {
        if check()? {
            return Ok(());
        }
        thread::sleep(Duration::from_millis(1));
    }
    Err(format!("Timed out waiting for {phase}"))
}

#[derive(Default)]
struct Report {
    cycle: usize,
    openings: Vec<Duration>,
    closings: Vec<Duration>,
    size_fallbacks: usize,
    hide_fallbacks: usize,
}

impl Report {
    fn collect(&mut self, receive: mpsc::Receiver<Result<Sample, String>>) -> Result<(), String> {
        self.save("running", None)?;
        for cycle in 1..=CYCLES {
            self.cycle = cycle;
            let timeout = Duration::from_secs(if cycle == 1 { 35 } else { 10 });
            let sample = receive
                .recv_timeout(timeout)
                .map_err(|error| format!("Worker: {error}"))??;
            self.openings.push(sample.open);
            self.closings.push(sample.hide);
            self.size_fallbacks = sample.size_fallbacks;
            self.hide_fallbacks += usize::from(sample.hide_fallback);
            if cycle % 25 == 0 && cycle < CYCLES {
                self.save("running", None)?;
            }
        }
        Ok(())
    }

    fn save(&self, status: &str, error: Option<&str>) -> Result<(), String> {
        let path = limita_core::paths::home().join("panel-bench.json");
        let data = json!({
            "status": status, "cycle": self.cycle, "completed": self.openings.len(), "error": error,
            "fallbacks": self.size_fallbacks + self.hide_fallbacks,
            "sizeFallbacks": self.size_fallbacks, "hideFallbacks": self.hide_fallbacks,
            "openMs": timings(&self.openings), "hideMs": timings(&self.closings)
        });
        limita_core::claude_cache::write_atomically(&path, data.to_string().as_bytes())
    }
}

fn timings(samples: &[Duration]) -> Value {
    if samples.is_empty() {
        return Value::Null;
    }
    let mut sorted = samples.to_vec();
    sorted.sort_unstable();
    let ms = |p: usize| sorted[(p * sorted.len()).div_ceil(100) - 1].as_secs_f64() * 1000.0;
    json!({ "p50": ms(50), "p95": ms(95), "max": ms(100) })
}
