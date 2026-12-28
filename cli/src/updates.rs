//! Optional release checks are deliberately separate from repository scanning.
mod feed;
mod input;
mod install;

use std::sync::{
    Arc,
    atomic::{AtomicBool, AtomicU64, Ordering},
    mpsc,
};
use std::time::{Duration, Instant};

use jiff::Timestamp;
use serde::{Deserialize, Serialize};

use crate::app::App;
use feed::{Checked, Feed, Release, Signed};
pub use install::{Channel, Package};

pub const VERSION: &str = env!("CARGO_PKG_VERSION");
const CHECK_INTERVAL_SECONDS: i64 = 3 * 60 * 60;
const REMINDER_SECONDS: i64 = 24 * 60 * 60;
const ANNOUNCEMENT_DURATION: Duration = Duration::from_secs(8);

#[derive(Default, Debug, Clone, Serialize, Deserialize)]
#[serde(default)]
pub struct Preferences {
    pub disabled: bool,
    pub disclosed: bool,
    pub checked: Option<i64>,
    attempted: Option<i64>,
    skipped: Option<String>,
    later: Option<(String, i64)>,
    cached: Option<Signed>,
    pending: Option<String>,
}

impl Preferences {
    fn due(&self, now: i64) -> bool {
        if !self.disclosed || self.disabled {
            return false;
        }

        let Some(last) = self.attempted else {
            return true;
        };

        last > now || now.saturating_sub(last) >= CHECK_INTERVAL_SECONDS
    }

    fn hidden(&self, version: &str, now: i64) -> bool {
        if self.skipped.as_deref() == Some(version) {
            return true;
        }

        match &self.later {
            Some((deferred, deadline)) => deferred == version && *deadline > now,
            None => false,
        }
    }
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum CheckOrigin {
    Manual,
    Scheduled,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Error {
    Network,
    Unavailable,
    Signature,
    Invalid,
    Storage,
    Cancelled,
    Integrity,
    Launch,
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Panel {
    Intro,
    Overview,
    Confirm,
    Notes,
    Success,
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Action {
    Install,
    Download,
    Later,
    Skip,
    Check,
    Notes,
    Open,
    Close,
}

#[derive(Default)]
struct Progress {
    received: AtomicU64,
    cancel: AtomicBool,
}

enum Message {
    Checked(Result<Checked, Error>),
    Downloaded(Result<Package, Error>),
}

struct Job {
    rx: mpsc::Receiver<Message>,
    thread: std::thread::JoinHandle<()>,
}

pub struct Updater {
    pub offline: bool,
    pub panel: Option<Panel>,
    pub selected: usize,
    pub error: Option<Error>,
    pub available: Option<Release>,
    check_origin: Option<CheckOrigin>,
    pub handoff: Option<Package>,
    pub ready: Option<Package>,
    pub channel: Channel,
    pub announcement: Option<Instant>,
    pub started: Option<Instant>,
    initialized: bool,
    announced: Option<String>,
    job: Option<Job>,
    progress: Arc<Progress>,
    feed: Feed,
}

impl Updater {
    pub fn new(offline: bool) -> Self {
        let feed = Feed::official();
        Self {
            offline,
            channel: feed.channel,
            feed,
            initialized: false,
            panel: None,
            selected: 0,
            available: None,
            check_origin: None,
            announced: None,
            announcement: None,
            error: None,
            started: None,
            handoff: None,
            ready: None,
            job: None,
            progress: Arc::default(),
        }
    }

    pub fn visible(&self) -> bool {
        self.panel.is_some()
    }

    pub fn received(&self) -> u64 {
        self.progress.received.load(Ordering::Relaxed)
    }

    pub fn size(&self) -> u64 {
        self.available
            .as_ref()
            .and_then(|r| r.asset(self.channel))
            .map_or(0, |a| a.size)
    }

    pub fn downloading(&self) -> bool {
        self.started.is_some()
    }

    pub fn cancelling(&self) -> bool {
        self.downloading() && self.progress.cancel.load(Ordering::Relaxed)
    }

    pub fn actions(&self) -> Vec<Action> {
        use Action::*;

        if self.offline || self.checking() || self.downloading() {
            return vec![Close];
        }

        let mut actions = Vec::new();
        if self.available.is_some() {
            if self.ready.is_some() {
                actions.push(Install);
            } else if self.channel != Channel::Source {
                actions.push(Download);
            }
            actions.extend([Notes, Later, Skip]);
        }

        if self.ready.is_none() {
            actions.push(Check);
        }
        actions.extend([Open, Close]);
        actions
    }

    pub fn badge(&self, prefs: &Preferences) -> bool {
        if self.offline {
            return false;
        }
        if self.downloading() || self.ready.is_some() {
            return true;
        }

        let Some(release) = &self.available else {
            return false;
        };
        !prefs.hidden(&release.version, Timestamp::now().as_second())
    }

    pub fn checking(&self) -> bool {
        self.check_origin.is_some()
    }

    fn cancel_download(&self) {
        self.progress.cancel.store(true, Ordering::Relaxed);
    }

    fn show(&mut self, panel: Panel) {
        self.panel = Some(panel);
        self.selected = 0;
        self.announcement = None;
    }

    fn check(&mut self, origin: CheckOrigin) {
        if self.offline || self.job.is_some() || self.ready.is_some() {
            return;
        }

        self.check_origin = Some(origin);
        self.error = None;

        let feed = self.feed.clone();
        let (tx, rx) = mpsc::channel();
        let thread = std::thread::spawn(move || {
            let result = feed.check();
            let _ = tx.send(Message::Checked(result));
        });

        self.job = Some(Job { rx, thread });
    }

    fn download(&mut self, prefs: &Preferences) {
        if self.offline || self.job.is_some() || self.channel == Channel::Source {
            return;
        }
        let Some(signed) = prefs.cached.clone() else {
            return;
        };

        self.progress = Arc::default();
        self.started = Some(Instant::now());
        self.error = None;

        let feed = self.feed.clone();
        let progress = self.progress.clone();
        let (tx, rx) = mpsc::channel();
        let thread = std::thread::spawn(move || {
            let result = feed.download(&signed, &progress);
            let _ = tx.send(Message::Downloaded(result));
        });

        self.job = Some(Job { rx, thread });
    }

    fn poll(&mut self) -> Option<Message> {
        let job = self.job.as_ref()?;

        let message = match job.rx.try_recv() {
            Ok(msg) => msg,
            Err(mpsc::TryRecvError::Empty) => {
                return None;
            }
            Err(mpsc::TryRecvError::Disconnected) if self.checking() => {
                Message::Checked(Err(Error::Network))
            }
            Err(mpsc::TryRecvError::Disconnected) => Message::Downloaded(Err(Error::Network)),
        };

        self.job = None;
        Some(message)
    }
}

impl Drop for Updater {
    fn drop(&mut self) {
        if self.downloading()
            && let Some(job) = self.job.take()
        {
            self.cancel_download();

            // Give the worker a chance to remove its private staging directory.
            let _ = job.thread.join();
        }
    }
}

impl App {
    // Metadata may arrive while the user is editing unrelated settings.
    // Save only the committed preferences and keep the draft reversible.
    fn persist_updates(&mut self) {
        let settings = if let Some(old) = self.before.as_mut() {
            let disabled = old.updates.disabled;
            old.updates = self.settings.updates.clone();
            old.updates.disabled = disabled;
            old.clone()
        } else {
            self.settings.clone()
        };
        self.persist(|db| db.save_settings(&settings));
    }

    pub fn show_updates(&mut self) {
        self.updater.show(Panel::Overview);

        let now = Timestamp::now().as_second();
        let fresh = self.settings.updates.checked.is_some_and(|last| {
            let age = now.saturating_sub(last);
            (0..CHECK_INTERVAL_SECONDS).contains(&age)
        });
        if !fresh || self.updater.available.is_none() {
            self.updater.check(CheckOrigin::Manual);
        }
    }

    pub fn check_updates_now(&mut self) {
        self.updater.show(Panel::Overview);
        self.updater.check(CheckOrigin::Manual);
    }

    fn initialize_updates(&mut self) {
        self.updater.initialized = true;
        let prefs = &mut self.settings.updates;

        if prefs.pending.as_deref() == Some(VERSION) {
            prefs.pending = None;
            self.updater.show(Panel::Success);
            self.persist_updates();
            return;
        }

        if self.updater.offline {
            return;
        }
        if !prefs.disclosed {
            self.updater.show(Panel::Intro);
            return;
        }

        if !prefs.disabled
            && let Some(cached) = &prefs.cached
        {
            self.updater.available = self.updater.feed.parse(cached).ok().flatten();
        }
    }

    pub fn update_release(&mut self) -> bool {
        if !self.updater.initialized {
            if !self.menus.is_empty() || self.input.is_some() {
                return false;
            }

            self.initialize_updates();
            return true;
        }

        let now = Timestamp::now().as_second();
        let mut redraw = self.updater.downloading();
        if let Some(message) = self.updater.poll() {
            self.update_result(message, now);
            redraw = true;
        }

        let idle = self.can_schedule_update();
        if idle && !self.updater.offline && self.settings.updates.due(now) {
            self.updater.check(CheckOrigin::Scheduled);
        }

        let announcement_changed = self.update_announcement(idle);
        redraw || announcement_changed
    }

    fn can_schedule_update(&self) -> bool {
        let free = self.updater.job.is_none() && self.updater.ready.is_none();
        let dashboard = self.menus.is_empty() && self.viewer.is_none() && self.story.is_none();

        free && dashboard && !self.updater.visible() && !self.quit
    }

    fn update_announcement(&mut self, idle: bool) -> bool {
        let expired = self
            .updater
            .announcement
            .is_some_and(|start| start.elapsed() >= ANNOUNCEMENT_DURATION);
        if expired {
            self.updater.announcement = None;
        }

        if !idle || !self.updater.badge(&self.settings.updates) {
            return expired;
        }
        let Some(release) = &self.updater.available else {
            return expired;
        };
        if self.updater.announced.as_ref() == Some(&release.version) {
            return expired;
        }

        self.updater.announced = Some(release.version.clone());
        self.updater.announcement = Some(Instant::now());
        true
    }

    fn update_result(&mut self, msg: Message, now: i64) {
        self.updater.selected = 0;
        match msg {
            Message::Checked(result) => {
                self.finish_check(result, now);
                self.persist_updates();
            }
            Message::Downloaded(result) => self.finish_download(result),
        }
    }

    fn finish_check(&mut self, result: Result<Checked, Error>, now: i64) {
        let origin = self.updater.check_origin.take();
        self.updater.available = None;

        let prefs = &mut self.settings.updates;
        prefs.attempted = Some(now);
        prefs.cached = None;

        match result {
            Ok(Checked { signed, release }) => {
                prefs.checked = Some(now);
                prefs.cached = release.as_ref().map(|_| signed);
                self.updater.available = release;

                if origin == Some(CheckOrigin::Manual) {
                    prefs.skipped = None;
                    prefs.later = None;
                }
            }
            Err(error) => self.updater.error = Some(error),
        }
    }

    fn finish_download(&mut self, result: Result<Package, Error>) {
        let cancelled = self.updater.cancelling();
        self.updater.started = None;

        if cancelled {
            self.updater.error = Some(Error::Cancelled);
            return;
        }

        match result {
            Ok(package) => {
                self.updater.ready = Some(package);
                if self.updater.visible() {
                    self.handoff_update();
                }
            }
            Err(error) => self.updater.error = Some(error),
        }
    }

    fn handoff_update(&mut self) {
        let Some(package) = self.updater.ready.take() else {
            return;
        };

        self.settings.updates.pending = Some(package.version.clone());
        self.persist_updates();

        self.cancel_refresh();
        self.updater.handoff = Some(package);
        self.quit = true;
    }
}

#[cfg(test)]
mod tests;
