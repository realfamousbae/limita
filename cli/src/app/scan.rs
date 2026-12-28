use std::path::PathBuf;
use std::sync::Arc;
use std::sync::mpsc::{self, TryRecvError};
use std::thread;

use super::{App, Progress};
use crate::git;
use crate::menu::Page;
use crate::model::{Repo, Snapshot};

const SCAN_QUEUE_CAPACITY: usize = 2;
const MESSAGES_PER_FRAME: usize = 4;

pub(super) enum Message {
    Found {
        paths: Vec<PathBuf>,
        unreadable: usize,
    },
    Scan(Box<Snapshot>),
    Unchanged,
    Failed(Repo),
    Done,
}

fn unchanged(previous: &Snapshot, current: &Snapshot) -> bool {
    // The scanner reuses the commit allocation only if the refs match.
    Arc::ptr_eq(&previous.commits, &current.commits)
        && previous.repo == current.repo
        && previous.events == current.events
        && previous.reflog_range == current.reflog_range
        && previous.partial == current.partial
}

fn scan_repo(repo: Repo, cache: &[Snapshot]) -> Message {
    let previous = cache.iter().find(|old| old.repo.common == repo.common);
    let Ok(snapshot) = git::scan(&repo, previous) else {
        return Message::Failed(repo);
    };

    if previous.is_some_and(|old| unchanged(old, &snapshot)) {
        return Message::Unchanged;
    }

    Message::Scan(Box::new(snapshot))
}

impl App {
    pub fn active(&self) -> bool {
        self.worker.is_some() || self.searching()
    }

    pub fn searching(&self) -> bool {
        self.discovery.is_some()
    }

    pub fn cancel_refresh(&mut self) {
        self.worker = None;
        self.discovery = None;
    }

    pub fn restrict_cache(&mut self) {
        let settings = &self.settings;
        self.data.retain(|snapshot| {
            let paths = &snapshot.repo.paths;
            !paths.is_empty()
                && paths.iter().all(|path| {
                    let under_root = settings.roots.iter().any(|root| path.starts_with(root));
                    under_root && !settings.excludes(path)
                })
        });

        let paths: Vec<_> = self
            .data
            .iter()
            .map(|snapshot| snapshot.repo.common.clone())
            .collect();
        self.persist(|db| db.retain(&paths));
    }

    pub fn preview_folders(&mut self) {
        let roots = self.settings.roots.clone();
        let excluded = self.settings.excluded.clone();
        let (send, receive) = mpsc::channel();
        self.discovery = Some(receive);

        thread::spawn(move || {
            let _ = send.send(git::discover(&roots, &excluded));
        });
    }

    pub fn refresh(&mut self) {
        self.load_activity();
        let roots = self.settings.roots.clone();
        let excluded = self.settings.excluded.clone();
        let cache = self.data.clone();

        let (send, receive) = mpsc::sync_channel(SCAN_QUEUE_CAPACITY);
        self.worker = Some(receive);
        self.progress = Progress::default();

        thread::spawn(move || {
            let (repos, unreadable) = git::discover(&roots, &excluded);
            let paths = repos.iter().map(|repo| repo.common.clone()).collect();
            if send.send(Message::Found { paths, unreadable }).is_err() {
                return;
            }

            for repo in repos {
                let result = scan_repo(repo, &cache);
                if send.send(result).is_err() {
                    return;
                }
            }

            let _ = send.send(Message::Done);
        });
    }

    pub(super) fn update_workspace(&mut self) -> bool {
        if let Some(viewer) = &mut self.viewer {
            return viewer.update();
        }

        if let Some(preview) = &self.discovery {
            let result = preview.try_recv();
            return self.finish_preview(result);
        }

        // Detail views hold indices into the current snapshots and report.
        let inspecting = !self.menus.is_empty() || self.story.is_some() || self.updater.visible();
        if self.worker.is_none() || inspecting {
            return false;
        }

        self.drain_scan_messages()
    }

    fn finish_preview(&mut self, result: Result<(Vec<Repo>, usize), TryRecvError>) -> bool {
        match result {
            Ok((repos, unreadable)) => {
                self.discovery = None;
                self.preview = repos;
                self.discovery_errors = unreadable;
                self.open(Page::Review);
            }
            Err(TryRecvError::Disconnected) => {
                self.discovery = None;
                self.notice = Some(self.t("Поиск прерван", "Discovery interrupted"));
            }
            Err(TryRecvError::Empty) => {
                return false;
            }
        }

        true
    }

    fn drain_scan_messages(&mut self) -> bool {
        let mut redraw = false;
        let mut data_changed = false;

        for _ in 0..MESSAGES_PER_FRAME {
            let Some(receiver) = &self.worker else {
                break;
            };

            match receiver.try_recv() {
                Ok(message) => {
                    redraw = true;
                    data_changed |= self.apply_scan_message(message);
                }
                Err(TryRecvError::Empty) => {
                    break;
                }
                Err(TryRecvError::Disconnected) => {
                    self.worker = None;
                    self.notice = Some(self.t("Обновление прервано", "Scan interrupted"));
                    return true;
                }
            }
        }

        if data_changed {
            let reset_selection = !self.active() || self.report.rows.is_empty();
            self.recalculate(reset_selection);
        }

        redraw
    }

    // A progress update can repaint the screen without rebuilding the report.
    fn apply_scan_message(&mut self, message: Message) -> bool {
        match message {
            Message::Found { paths, unreadable } => {
                self.progress.unreadable = unreadable;
                self.progress.total = paths.len();

                let before = self.data.len();
                self.data
                    .retain(|snapshot| paths.contains(&snapshot.repo.common));
                self.persist(|db| db.retain(&paths));
                before != self.data.len()
            }
            Message::Scan(snapshot) => {
                self.progress.done += 1;
                self.save_snapshot(*snapshot);
                true
            }
            Message::Unchanged => {
                self.progress.done += 1;
                false
            }
            Message::Failed(repo) => {
                self.progress.done += 1;
                let path = repo.paths.first().unwrap_or(&repo.common);
                self.progress.failed.push(path.clone());
                self.data
                    .retain(|snapshot| snapshot.repo.common != repo.common);
                true
            }
            Message::Done => {
                self.worker = None;
                self.data.sort_by(|a, b| a.repo.paths.cmp(&b.repo.paths));
                true
            }
        }
    }

    fn save_snapshot(&mut self, snapshot: Snapshot) {
        self.persist(|db| db.save(&snapshot));

        let previous = self
            .data
            .iter_mut()
            .find(|old| old.repo.common == snapshot.repo.common);
        if let Some(old) = previous {
            *old = snapshot;
        } else {
            self.data.push(snapshot);
        }
    }
}
