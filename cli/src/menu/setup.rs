use std::collections::BTreeSet;

use super::choices::short_path;
use super::{Cmd, Dialog, Edit, Page, Setting};
use crate::{app::App, keys};

fn mark(active: bool) -> &'static str {
    if active { "●" } else { "○" }
}

impl App {
    pub(super) fn root_choices(&self, menu: &mut Dialog) {
        menu.title = self
            .t("Где искать проекты?", "Where are your projects?")
            .into();
        menu.hint = self
            .t(
                "Enter убирает папку. L меняет язык.",
                "Enter removes a path. L for language",
            )
            .into();

        menu.add(
            self.t("Найти репозитории", "Find repositories"),
            Cmd::Preview,
        );
        menu.add(
            self.t("+  Добавить папку", "+  Add folder"),
            Cmd::Edit(Edit::Root),
        );
        menu.add(
            self.t("−  Исключить подпапку", "−  Exclude folder"),
            Cmd::Edit(Edit::Exclude),
        );

        let language = self.t("Язык   Русский  /  EN", "Language   English  /  RU");
        menu.add(language, Cmd::Change(Setting::Language));
        let updates = self.t("Проверка GitHub · 3 ч", "GitHub checks · 3h");
        menu.add(
            format!("{updates}   {}", self.update_status()),
            Cmd::Change(Setting::AutomaticUpdates),
        );

        for (index, path) in self.settings.roots.iter().enumerate() {
            menu.add(
                format!("✓  {}", short_path(path)),
                Cmd::Change(Setting::RemoveRoot(index)),
            );
        }
        for path in &self.settings.excluded {
            menu.add(
                format!("×  {}", short_path(path)),
                Cmd::Change(Setting::Exclusion(path.clone())),
            );
        }
    }

    pub(super) fn review_choices(&self, menu: &mut Dialog) {
        let title = self.t("Найдено проектов", "Projects found");
        menu.title = format!("{title}  {}", self.preview.len());
        menu.hint = if self.discovery_errors > 0 {
            let warning = self.t("Не удалось прочитать", "Could not read");
            format!("{warning}  {}", self.discovery_errors)
        } else if self.preview.is_empty() {
            self.t("Esc — выбрать другие папки", "Esc to change folders")
                .into()
        } else {
            self.t(
                "Enter включает и исключает папки",
                "Enter includes or excludes folders",
            )
            .into()
        };

        menu.add(
            self.t("Перейти к профилям", "Continue to profiles"),
            Cmd::Suggest,
        );
        for path in self.preview.iter().flat_map(|repo| &repo.paths) {
            let included = mark(!self.settings.excludes(path));
            let label = format!("{included}  {}", short_path(path));
            menu.add(label, Cmd::Change(Setting::Exclusion(path.clone())));
        }
    }

    pub(super) fn profile_choices(&self, menu: &mut Dialog) {
        menu.title = self.t("Ваши профили", "Your profiles").into();
        menu.hint = self
            .t(
                "Проверьте email в каждом профиле.",
                "Check the emails in each profile.",
            )
            .into();

        let start = if self.settings.has_author_emails() {
            self.t("Сохранить и открыть итоги", "Save and open recap")
        } else {
            self.t("Смотреть всех авторов", "View all authors")
        };
        menu.add(start, Cmd::Apply);
        menu.add(
            self.t("+  Новый профиль", "+  New profile"),
            Cmd::Edit(Edit::Profile),
        );

        for (index, profile) in self.settings.profiles.iter().enumerate() {
            let emails = profile.emails.join(", ");
            let ssh = if profile.fingerprints.is_empty() {
                ""
            } else {
                "SSH"
            };
            let label = format!("{}   {emails}   {ssh}", profile.name);
            menu.add(label, Cmd::Go(Page::Profile(index)));
        }
    }

    pub(super) fn profile_editor(&self, menu: &mut Dialog, index: usize) {
        let profile = &self.settings.profiles[index];
        menu.title = profile.name.clone();
        menu.hint = self
            .t(
                "Enter добавляет или убирает адрес.",
                "Enter adds or removes an address.",
            )
            .into();

        menu.add(self.t("Готово", "Done"), Cmd::Back);
        menu.add(
            self.t("Изменить название", "Rename profile"),
            Cmd::Edit(Edit::Name(index)),
        );
        menu.add(
            self.t("+  Добавить email", "+  Add email"),
            Cmd::Edit(Edit::Email(index)),
        );
        let keys = self.t("Публичные SSH-ключи", "Public SSH keys");
        let key_count = profile.fingerprints.len();
        menu.add(format!("{keys}   {key_count}"), Cmd::Go(Page::Keys(index)));

        let known_repos = self.data.iter().map(|snapshot| &snapshot.repo);
        let repos = self.preview.iter().chain(known_repos);
        let addresses = repos.flat_map(|repo| &repo.emails);
        let suggested: BTreeSet<_> = addresses.chain(&profile.emails).collect();
        for email in suggested {
            let selected = mark(profile.emails.contains(email));
            let change = Setting::Email(index, email.clone());
            menu.add(format!("{selected}  {email}"), Cmd::Change(change));
        }

        menu.add(
            self.t("Удалить профиль", "Remove profile"),
            Cmd::RemoveProfile(index),
        );
    }

    pub(super) fn key_choices(&self, menu: &mut Dialog, index: usize) {
        menu.title = self
            .t("SSH   Привязка к профилю", "SSH   Profile shortcuts")
            .into();
        menu.hint = self
            .t(
                "Ключ выбирает профиль. Авторство определяется по email.",
                "Keys select profiles. Git emails determine authorship.",
            )
            .into();

        let fingerprints = &self.settings.profiles[index].fingerprints;
        let mut keys = keys::public_keys();
        for saved in fingerprints {
            if !keys.iter().any(|(_, key)| key == saved) {
                keys.push(("—".to_string(), saved.clone()));
            }
        }

        for (file, key) in keys {
            let selected = mark(fingerprints.contains(&key));
            menu.add(
                format!("{selected}  {file}  {key}"),
                Cmd::Change(Setting::Key(index, key)),
            );
        }
        menu.add(self.t("Готово", "Done"), Cmd::Back);
    }
}
