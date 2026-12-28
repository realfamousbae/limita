use std::collections::BTreeMap;

use super::{Page, Setting};
use crate::app::{App, Author, Progress};
use crate::model::{Profile, Scope};
use crate::vault::Vault;

impl App {
    pub(super) fn start_preview(&mut self) {
        if self.settings.roots.is_empty() {
            self.notice = Some(self.t("Добавьте папку", "Add a folder"));
            return;
        }

        self.preview_folders();
    }

    pub(super) fn review_profiles(&mut self) {
        if self.settings.profiles.is_empty() {
            self.settings.profiles = self.suggest_profiles();
        }

        self.open(Page::Profiles);
    }

    fn suggest_profiles(&self) -> Vec<Profile> {
        let mut emails = BTreeMap::new();
        for repo in &self.preview {
            if repo.paths.iter().all(|path| self.settings.excludes(path)) {
                continue;
            }

            for email in &repo.emails {
                emails.entry(email.to_ascii_lowercase()).or_insert(email);
            }
        }

        let label = self.t("Профиль", "Profile");
        emails
            .into_values()
            .enumerate()
            .map(|(index, email)| Profile {
                name: format!("{label} {}", index + 1),
                emails: vec![email.clone()],
                ..Profile::default()
            })
            .collect()
    }

    pub(super) fn change_setting(&mut self, change: Setting) {
        if matches!(change, Setting::AutomaticUpdates) && self.updater.offline {
            self.notice = Some(self.t(
                "Сеть отключена ключом --offline",
                "Networking disabled by --offline",
            ));
            return;
        }

        let settings = &mut self.settings;
        match change {
            Setting::RemoveRoot(index) => {
                settings.roots.remove(index);
            }
            Setting::Exclusion(path) => toggle(&mut settings.excluded, path),
            Setting::Email(index, email) => toggle(&mut settings.profiles[index].emails, email),
            Setting::Key(index, key) => toggle(&mut settings.profiles[index].fingerprints, key),

            Setting::Language => settings.english = !settings.english,
            Setting::Motion => settings.reduced_motion = !settings.reduced_motion,
            Setting::Limita => settings.limita_disabled = !settings.limita_disabled,
            Setting::Files => settings.all_files = !settings.all_files,
            Setting::Theme => settings.theme = settings.theme.next_mode(),
            Setting::AutomaticUpdates => settings.updates.disabled = !settings.updates.disabled,
        }

        self.reload();
    }

    pub(super) fn apply_settings(&mut self) {
        if self.settings.roots.is_empty() {
            self.notice = Some(self.t("Добавьте папку", "Add a folder"));
            return;
        }

        if !self.updater.offline {
            self.settings.updates.disclosed = true;
        }

        let settings = self.settings.clone();
        let rescan = self
            .before
            .as_ref()
            .is_none_or(|old| old.roots != settings.roots || old.excluded != settings.excluded);
        self.persist(|db| db.save_settings(&settings));

        let profiles_changed = self
            .before
            .take()
            .is_none_or(|old| old.profiles != settings.profiles);
        if profiles_changed {
            self.author = Author::from_settings(&settings);
        }

        self.load_activity();
        self.menus.clear();
        self.preview.clear();
        if rescan {
            self.filter.scope = Scope::All;
            self.restrict_cache();
            self.refresh();
        }

        self.recalculate(profiles_changed || rescan);
    }

    pub(super) fn clear_cache(&mut self) {
        self.cancel_refresh();
        self.data.clear();
        self.progress = Progress::default();
        self.persist(Vault::clear);

        self.menus.clear();
        if let Some(saved) = self.before.take() {
            self.settings = saved;
        }
        self.recalculate(true);

        if self.notice.is_none() {
            self.notice = Some(self.t("Кэш очищен. R — пересчитать", "Cache cleared. R to rescan"));
        }
    }

    pub(super) fn erase_data(&mut self) {
        self.cancel_refresh();
        if let Some(db) = self.vault.take()
            && db.erase().is_err()
        {
            self.notice = Some(self.t("Не удалось удалить все данные", "Could not erase all data"));
            self.back();
            return;
        }

        self.quit = true;
    }
}

fn toggle<T: PartialEq>(list: &mut Vec<T>, value: T) {
    if let Some(index) = list.iter().position(|item| *item == value) {
        list.remove(index);
    } else {
        list.push(value);
    }
}
