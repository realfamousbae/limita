use crossterm::event::KeyCode;
use jiff::Timestamp;

use super::{Action, CheckOrigin, Error, Panel, REMINDER_SECONDS, install};
use crate::app::App;

impl App {
    pub fn update_key(&mut self, code: KeyCode) {
        let Some(panel) = self.updater.panel else {
            return;
        };

        match panel {
            Panel::Notes => self.notes_key(code),
            Panel::Success => self.success_key(code),
            Panel::Confirm | Panel::Intro => self.confirmation_key(panel, code),
            Panel::Overview if self.updater.downloading() => self.download_key(code),
            Panel::Overview => self.overview_key(code),
        }
    }

    fn notes_key(&mut self, code: KeyCode) {
        let selected = self.updater.selected;
        match code {
            KeyCode::Esc | KeyCode::Enter if self.updater.available.is_some() => {
                self.updater.show(Panel::Overview)
            }
            KeyCode::Esc | KeyCode::Enter => self.updater.panel = None,
            KeyCode::Down | KeyCode::PageDown => {
                self.updater.selected = (selected + 1).min(self.notes_scroll_limit());
            }
            KeyCode::Up | KeyCode::PageUp => self.updater.selected = selected.saturating_sub(1),
            KeyCode::Home => self.updater.selected = 0,
            _ => {}
        }
    }

    fn success_key(&mut self, code: KeyCode) {
        match code {
            KeyCode::Enter | KeyCode::Esc => self.updater.panel = None,
            KeyCode::Char('n') => self.updater.show(Panel::Notes),
            _ => {}
        }
    }

    fn download_key(&mut self, code: KeyCode) {
        match code {
            KeyCode::Esc => self.updater.cancel_download(),
            KeyCode::Char('u') | KeyCode::Enter => self.updater.panel = None,
            _ => {}
        }
    }

    fn overview_key(&mut self, code: KeyCode) {
        let actions = self.updater.actions();
        let count = actions.len();
        let selected = self.updater.selected;

        match code {
            KeyCode::Esc | KeyCode::Char('u') => self.updater.panel = None,
            KeyCode::Down | KeyCode::Tab => self.updater.selected = (selected + 1) % count,
            KeyCode::Up | KeyCode::BackTab => {
                self.updater.selected = (selected + count - 1) % count
            }
            KeyCode::Enter => self.update_action(actions[selected.min(count - 1)]),
            _ => {}
        }
    }

    fn confirmation_key(&mut self, panel: Panel, code: KeyCode) {
        let selected = self.updater.selected;
        match code {
            KeyCode::Left | KeyCode::Up => self.updater.selected = 0,
            KeyCode::Right | KeyCode::Down => self.updater.selected = 1,
            KeyCode::Tab | KeyCode::BackTab => self.updater.selected = 1 - selected,
            KeyCode::Enter | KeyCode::Esc if panel == Panel::Intro => {
                // The first button enables checks. Escape always declines.
                self.settings.updates.disabled = code == KeyCode::Esc || selected == 1;
                self.settings.updates.disclosed = true;

                self.updater.panel = None;
                self.persist_updates();
            }
            KeyCode::Enter | KeyCode::Esc => {
                let accepted = code == KeyCode::Enter && selected == 1;
                self.updater.show(Panel::Overview);

                if accepted {
                    self.updater.download(&self.settings.updates);
                }
            }
            _ => {}
        }
    }

    pub(super) fn update_action(&mut self, action: Action) {
        match action {
            Action::Download => self.updater.show(Panel::Confirm),
            Action::Install => self.handoff_update(),
            Action::Notes => self.updater.show(Panel::Notes),
            Action::Check => self.updater.check(CheckOrigin::Manual),
            Action::Open if !self.updater.offline => {
                if install::open_release().is_err() {
                    self.updater.error = Some(Error::Launch);
                }
            }
            Action::Later | Action::Skip => self.dismiss_release(action),
            Action::Open | Action::Close => self.updater.panel = None,
        }
    }

    fn dismiss_release(&mut self, action: Action) {
        if let Some(release) = &self.updater.available {
            let prefs = &mut self.settings.updates;
            let version = release.version.clone();

            if action == Action::Skip {
                prefs.later = None;
                prefs.skipped = Some(version);
            } else {
                let deadline = Timestamp::now().as_second() + REMINDER_SECONDS;
                prefs.skipped = None;
                prefs.later = Some((version, deadline));
                self.updater.announced = None;
            }

            self.persist_updates();
        }

        self.updater.ready = None;
        self.updater.panel = None;
    }
}
