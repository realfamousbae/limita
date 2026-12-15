//! One scanner for the dashboard. Layout and spending changes only read the published snapshot.
use std::collections::BTreeMap;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

use chrono::Local;
use limita_core::activity::{ActivityReader, Days};
use limita_core::Service;
use tauri::{AppHandle, Emitter, Manager};

use crate::panel::{self, Mode, Panel};

type History = BTreeMap<Service, Days>;

#[derive(Default)]
struct State {
    days: Arc<History>,
    completed: Option<Instant>,
    scanning: bool,
    pending: Option<Vec<Service>>,
}

impl State {
    fn request(&mut self, services: &[Service], force: bool) -> bool {
        if services.is_empty() { return false; }
        if self.scanning {
            // A second open can race cancellation, but never start two readers.
            self.pending = Some(services.to_vec());
            return false;
        }
        let fresh = self.completed.is_some_and(|t| t.elapsed() < Duration::from_secs(60));
        if !force && fresh && services.iter().all(|id| self.days.contains_key(id)) {
            return false;
        }
        self.scanning = true;
        true
    }
}

#[derive(Default)]
pub struct ActivityCache {
    reader: ActivityReader,
    state: Mutex<State>,
    expanded: AtomicBool,
}

impl ActivityCache {
    pub fn set_expanded(&self, expanded: bool) {
        self.expanded.store(expanded, Ordering::Relaxed);
    }

    pub fn snapshot(self: &Arc<Self>, app: &AppHandle, enabled: &[Service], refresh: Option<bool>) -> (Arc<History>, bool) {
        let local: Vec<_> = enabled.iter().copied().filter(|s| matches!(s, Service::Claude | Service::Codex)).collect();
        let mut state = self.state.lock().unwrap_or_else(|e| e.into_inner());
        if refresh.is_some_and(|force| state.request(&local, force)) {
            let cache = self.clone();
            let app = app.clone();
            tauri::async_runtime::spawn_blocking(move || cache.scan(&app, local));
        }
        (state.days.clone(), state.scanning)
    }

    fn scan(&self, app: &AppHandle, mut services: Vec<Service>) {
        let panel = app.state::<Arc<Panel>>();
        let active = || self.expanded.load(Ordering::Relaxed) && panel.mode() == Mode::Dashboard;
        loop {
            let days = self.reader.read_while(&services, &Local, &active);
            let mut state = self.state.lock().unwrap_or_else(|e| e.into_inner());
            let cancelled = days.is_none();
            if let Some(days) = days {
                state.days = Arc::new(days);
                state.completed = Some(Instant::now());
            }
            if let Some(next) = state.pending.take() {
                if active() && (cancelled || next != services) {
                    services = next;
                    continue;
                }
            }
            state.scanning = false;
            drop(state);
            if active() { let _ = app.emit_to(panel::WINDOW, "activity-changed", ()); }
            return;
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_one_scan_and_only_after_expiry_or_explicit_refresh() {
        let mut state = State::default();
        assert!(!state.request(&[], true));
        assert!(state.request(&[Service::Codex], false));
        assert!(!state.request(&[Service::Codex], true));
        state.scanning = false;
        state.days = Arc::new([(Service::Codex, Days::new())].into());
        state.completed = Some(Instant::now());
        assert!(!state.request(&[Service::Codex], false));
        assert!(state.request(&[Service::Codex], true));
        state.scanning = false;
        state.completed = Some(Instant::now() - Duration::from_secs(61));
        assert!(state.request(&[Service::Codex], false));
    }
}
