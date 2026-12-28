use std::collections::BTreeSet;
use std::path::Path;

use jiff::Zoned;

use super::*;
use crate::{limita, stats};

pub fn short_path(path: &Path) -> String {
    let path = display_path(path);
    if let Some(home) = dirs::home_dir()
        && let Ok(relative) = path.strip_prefix(display_path(&home))
    {
        return format!("~/{}", relative.display());
    }

    path.display().to_string()
}

#[cfg(windows)]
fn display_path(path: &Path) -> std::borrow::Cow<'_, Path> {
    use std::borrow::Cow;

    let Some(text) = path.to_str() else {
        return Cow::Borrowed(path);
    };
    if let Some(unc) = text.strip_prefix(r"\\?\UNC\") {
        return Cow::Owned(PathBuf::from(format!(r"\\{unc}")));
    }

    let display = text.strip_prefix(r"\\?\").unwrap_or(text);
    Cow::Borrowed(Path::new(display))
}

#[cfg(not(windows))]
fn display_path(path: &Path) -> &Path {
    path
}

const CONFIRM_CACHE_CLEAR: Page = Page::Confirm(false);
const CONFIRM_DATA_ERASE: Page = Page::Confirm(true);

impl Dialog {
    // Headings are display-only. Search and keyboard navigation both index
    // the same filtered list of commands.
    pub(crate) fn choices<'a>(
        &'a self,
        app: &'a App,
    ) -> impl Iterator<Item = (&'a str, bool, Option<&'static str>)> {
        let mut previous = None;
        self.filtered().map(move |(label, command)| {
            let current = self.is_current(app, command);
            let section = self.section(app, command);
            let heading = section.filter(|_| section != previous);
            previous = section;

            (label.as_str(), current, heading)
        })
    }

    fn is_current(&self, app: &App, command: &Cmd) -> bool {
        match command {
            Cmd::Period(period) => {
                std::mem::discriminant(period) == std::mem::discriminant(&app.filter.period)
            }
            Cmd::Edit(Edit::Range) => matches!(app.filter.period, Period::Custom(_)),
            Cmd::Scope(scope) => matches!(self.page, Page::Scopes) && scope == &app.filter.scope,
            Cmd::Author(author) => author == &app.author,
            Cmd::ChoosePalette(palette) => *palette == app.settings.palette,
            _ => false,
        }
    }

    fn section(&self, app: &App, command: &Cmd) -> Option<&'static str> {
        if !matches!(self.page, Page::Settings) {
            return None;
        }

        match command {
            Cmd::Go(Page::Roots) => Some(app.t("Источники", "Sources")),
            Cmd::Go(Page::Profiles) => Some(app.t("Профили", "Profiles")),
            Cmd::Change(Setting::Language | Setting::Theme | Setting::Files | Setting::Motion)
            | Cmd::Go(Page::Palette) => Some(app.t("Интерфейс", "Interface")),
            Cmd::Edit(Edit::DiffLimit) => Some("Diff"),
            Cmd::Change(Setting::AutomaticUpdates) | Cmd::ShowUpdates => {
                Some(app.t("Обновления", "Updates"))
            }
            Cmd::Change(Setting::Limita) | Cmd::Go(Page::Confirm(_)) => {
                Some(app.t("Данные", "Data"))
            }
            _ => None,
        }
    }
}

impl App {
    pub(super) fn dialog(&self, page: Page) -> Dialog {
        let mut menu = Dialog::new(page.clone());
        match page {
            Page::Roots => self.root_choices(&mut menu),
            Page::Review => self.review_choices(&mut menu),
            Page::Profiles => self.profile_choices(&mut menu),
            Page::Profile(index) => self.profile_editor(&mut menu, index),
            Page::Keys(index) => self.key_choices(&mut menu, index),

            Page::Settings => self.settings_choices(&mut menu),
            Page::Palette => self.palette_choices(&mut menu),
            Page::Confirm(erase_all) => self.confirm_deletion(&mut menu, erase_all),
            Page::Coverage => self.coverage_choices(&mut menu),

            Page::Period => self.period_choices(&mut menu),
            Page::Scopes => self.scope_choices(&mut menu),
            Page::Authors => self.author_choices(&mut menu),
            _ => self.details(&mut menu),
        }

        menu
    }

    pub(super) fn update_status(&self) -> &'static str {
        if self.updater.offline {
            return "--offline";
        }

        if self.settings.updates.disabled {
            self.t("Выкл.", "Off")
        } else {
            self.t("Вкл.", "On")
        }
    }

    fn settings_choices(&self, menu: &mut Dialog) {
        menu.title = self.t("Настройки", "Settings").into();
        menu.hint = self
            .t("Esc отменяет изменения", "Esc discards changes")
            .into();
        menu.add(self.t("Сохранить изменения", "Save changes"), Cmd::Apply);

        let folders = self.t("Папки и исключения", "Folders and exclusions");
        let profiles = self.t("Профили и SSH-ключи", "Profiles and SSH keys");
        menu.add(folders, Cmd::Go(Page::Roots));
        menu.add(profiles, Cmd::Go(Page::Profiles));

        self.interface_choices(menu);

        let label = self.t("Строк до запроса", "Preview lines");
        let limit = crate::ui::number(self.settings.diff_limit());
        menu.add(format!("{label}   {limit}"), Cmd::Edit(Edit::DiffLimit));

        let label = self.t("Автопроверка GitHub · 3 ч", "GitHub auto-check · 3h");
        let updates = format!("{label}   {}", self.update_status());
        menu.add(updates, Cmd::Change(Setting::AutomaticUpdates));
        menu.add(self.t("Проверить сейчас…", "Check now…"), Cmd::ShowUpdates);

        if limita::default_path().is_some() {
            let limita = if self.settings.limita_disabled {
                self.t("Токены ИИ из Limita   Выкл.", "AI tokens from Limita   Off")
            } else {
                self.t("Токены ИИ из Limita   Вкл.", "AI tokens from Limita   On")
            };
            menu.add(limita, Cmd::Change(Setting::Limita));
        }

        menu.add(
            self.t("Очистить кэш…", "Clear cache…"),
            Cmd::Go(CONFIRM_CACHE_CLEAR),
        );
        if self.vault.is_some() {
            let erase = self.t("Удалить данные приложения…", "Erase application data…");
            menu.add(erase, Cmd::Go(CONFIRM_DATA_ERASE));
        }
    }

    fn interface_choices(&self, menu: &mut Dialog) {
        let language = self.t("Язык   Русский", "Language   English");
        menu.add(language, Cmd::Change(Setting::Language));

        let files = if self.settings.all_files {
            self.t("Файлы   Все", "Files   All")
        } else {
            self.t(
                "Файлы   Без сборок и lock-файлов",
                "Files   Exclude builds and lock files",
            )
        };
        menu.add(files, Cmd::Change(Setting::Files));

        let theme = match self.settings.theme {
            Theme::Auto => self.t("Авто", "Auto"),
            Theme::Light => self.t("Светлая", "Light"),
            Theme::Dark => self.t("Тёмная", "Dark"),
            Theme::Mono => self.t("Монохромная", "Monochrome"),
        };
        let mode = self.t("Режим терминала", "Terminal mode");
        menu.add(format!("{mode}   {theme}"), Cmd::Change(Setting::Theme));

        let palette = self.t("Палитра", "Palette");
        let name = self.settings.palette.name();
        menu.add(format!("{palette}   {name}"), Cmd::Go(Page::Palette));

        let motion = if self.settings.reduced_motion {
            self.t("Анимация   Выкл.", "Motion   Off")
        } else {
            self.t("Анимация   Вкл.", "Motion   On")
        };
        menu.add(motion, Cmd::Change(Setting::Motion));
    }

    fn palette_choices(&self, menu: &mut Dialog) {
        let monochrome =
            self.settings.theme == Theme::Mono || std::env::var_os("NO_COLOR").is_some();
        let hint = if monochrome {
            self.t(
                "Цвета отключены режимом терминала",
                "Terminal colors disabled",
            )
        } else {
            self.t(
                "↑↓ Пример   ✓ Текущая палитра",
                "↑↓ Preview   ✓ Current palette",
            )
        };
        menu.title = self.t("Цветовая палитра", "Color palette").into();
        menu.hint = hint.into();

        for palette in Palette::ALL {
            if palette == self.settings.palette {
                menu.selected = menu.items.len();
            }
            menu.add(palette.name(), Cmd::ChoosePalette(palette));
        }
    }

    fn confirm_deletion(&self, menu: &mut Dialog, erase_all: bool) {
        let command = if erase_all {
            menu.title = self.t("Удалить все данные?", "Erase all app data?").into();
            menu.hint = self
                .t(
                    "База, настройки и ключ приложения",
                    "Database, settings and app key",
                )
                .into();
            Cmd::EraseData
        } else {
            menu.title = self
                .t("Очистить кэш статистики?", "Clear statistics cache?")
                .into();
            menu.hint = self
                .t(
                    "Репозитории останутся без изменений",
                    "Repositories will remain unchanged",
                )
                .into();
            Cmd::ClearCache
        };

        menu.add(self.t("Отмена", "Cancel"), Cmd::Back);
        menu.add(self.t("Подтверждаю удаление", "Confirm deletion"), command);
    }

    fn coverage_choices(&self, menu: &mut Dialog) {
        menu.title = self.t("Источники данных", "Data sources").into();
        menu.hint = self
            .t(
                "Enter выбирает проект. R из сводки повторяет сканирование.",
                "Enter filters by repository. R on the dashboard rescans.",
            )
            .into();

        let unreadable = self.progress.unreadable;
        if unreadable > 0 {
            let label = self.t("Не удалось прочитать папок", "Unreadable folders");
            menu.add(format!("{label}  {unreadable}"), Cmd::Info);
        }
        for path in &self.progress.failed {
            let label = self.t("Ошибка Git", "Git error");
            menu.add(format!("×  {label}   {}", short_path(path)), Cmd::Info);
        }

        for snapshot in &self.data {
            let status = if snapshot.partial {
                self.t("Неполная история", "Partial history")
            } else {
                "✓"
            };
            for path in &snapshot.repo.paths {
                let scope = Scope::Repo(snapshot.repo.common.clone());
                menu.add(
                    format!("{status}   {}", short_path(path)),
                    Cmd::Scope(scope),
                );
            }
        }

        menu.add(self.t("Назад", "Back"), Cmd::Back);
    }

    fn period_choices(&self, menu: &mut Dialog) {
        menu.title = self.t("Период", "Period").into();
        menu.hint = self
            .t(
                "[ и ] — соседние периоды на сводке",
                "[ and ] shift periods in the recap",
            )
            .into();

        let today = Zoned::now().date();
        for (label, period) in [
            (self.t("День", "Day"), Period::Day(today)),
            (self.t("Неделя", "Week"), Period::Week(today)),
            (self.t("Месяц", "Month"), Period::Month(today)),
            (self.t("Квартал", "Quarter"), Period::Quarter(today)),
            (self.t("Год", "Year"), Period::Year(today)),
            (self.t("Всё время", "All time"), Period::All),
        ] {
            menu.add(label, Cmd::Period(period));
        }

        menu.add(
            self.t("Свой диапазон…", "Custom range…"),
            Cmd::Edit(Edit::Range),
        );
    }

    fn scope_choices(&self, menu: &mut Dialog) {
        menu.title = self
            .t("Папки и репозитории", "Folders and repositories")
            .into();
        menu.add(
            self.t("Все репозитории", "All repositories"),
            Cmd::Scope(Scope::All),
        );

        let roots = &self.settings.roots;
        let mut folders: BTreeSet<_> = roots.iter().map(PathBuf::as_path).collect();
        for path in self.data.iter().flat_map(|snapshot| &snapshot.repo.paths) {
            for parent in path.ancestors().skip(1) {
                if !roots.iter().any(|root| parent.starts_with(root)) {
                    break;
                }
                folders.insert(parent);
            }
        }

        for path in folders {
            let scope = Scope::Folder(path.to_path_buf());
            menu.add(format!("▸  {}/", short_path(path)), Cmd::Scope(scope));
        }

        for snapshot in &self.data {
            for path in &snapshot.repo.paths {
                let scope = Scope::Repo(snapshot.repo.common.clone());
                menu.add(format!("◆  {}", short_path(path)), Cmd::Scope(scope));
            }
        }
    }

    fn author_choices(&self, menu: &mut Dialog) {
        menu.title = self.t("Профиль или автор", "Profile or author").into();
        menu.add(
            self.t("Мои профили", "My profiles"),
            Cmd::Author(Author::Mine),
        );

        for (index, profile) in self.settings.profiles.iter().enumerate() {
            menu.add(profile.name.clone(), Cmd::Author(Author::Profile(index)));
            for key in &profile.fingerprints {
                let label = format!("  SSH  {}   {key}", profile.name);
                menu.add(label, Cmd::Author(Author::Profile(index)));
            }
        }

        menu.add(
            self.t("Все авторы", "All authors"),
            Cmd::Author(Author::All),
        );

        let mut emails = BTreeSet::<&str>::new();
        for snapshot in &self.data {
            if !stats::matches_scope(&snapshot.repo, &self.filter.scope) {
                continue;
            }

            emails.extend(snapshot.commits.iter().map(|commit| commit.email.as_str()));
            emails.extend(snapshot.events.iter().map(|event| event.email.as_str()));
        }

        for email in emails {
            menu.add(email, Cmd::Author(Author::Email(email.to_owned())));
        }
    }
}
