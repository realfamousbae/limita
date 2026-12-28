use std::cmp::Reverse;

use super::*;
use crate::{app::date, git, stats};

impl Subset {
    fn matches(&self, repo: usize, commit: &Commit, filter: &Filter) -> bool {
        match self {
            Self::All => true,
            Self::Project(project) => *project == repo,
            Self::Day(day) => date(commit.time).date() == *day,
            Self::Range(span) => span.contains(date(commit.time).date()),
            Self::Hour(hour) => date(commit.time).hour() as usize == *hour,
            Self::Weekday(day) => {
                date(commit.time).weekday().to_monday_zero_offset() as usize == *day
            }
            Self::File(project, path) => {
                *project == repo && commit.files.iter().any(|file| file.path == *path)
            }
            Self::Language(language) => commit.files.iter().any(|file| {
                let changed_text = !file.binary && (file.added != 0 || file.deleted != 0);
                changed_text
                    && stats::include_file(&file.path, filter.all_files)
                    && stats::language(&file.path) == language
            }),
        }
    }
}

impl App {
    pub(super) fn details(&self, menu: &mut Dialog) {
        match menu.page.clone() {
            Page::Help => self.help(menu),
            Page::Analysis(metric) => self.ranking(menu, metric),
            Page::Commits(subset) => self.commits(menu, subset),
            Page::Commit(repo, commit) => self.commit_detail(menu, repo, commit),
            Page::Project(index) => self.project_detail(menu, index),
            Page::Event(index) => self.event_detail(menu, index),
            _ => {
                return;
            }
        }

        if menu.items.is_empty() {
            menu.add(self.t("Нет данных · Назад", "No data · Back"), Cmd::Back);
        }
    }

    fn help(&self, menu: &mut Dialog) {
        menu.title = self.t("Управление", "Controls").into();
        for (key, ru, en) in [
            ("1–4", "Вкладки", "Switch tabs"),
            ("Tab / Shift+Tab", "Между блоками", "Switch panels"),
            ("← ↑ ↓ →", "Внутри блока", "Move in a panel"),
            ("Enter", "Подробности", "Show details"),
            ("Esc", "Назад", "Go back"),
            ("P", "Фильтр по датам", "Filter by dates"),
            ("F /", "Папка или проект", "Folder or repo"),
            ("A", "Автор или профиль", "Author or profile"),
            ("[ ]", "Смена периода", "Shift period"),
            ("C", "Список коммитов", "List commits"),
            ("D", "Diff всего коммита", "Commit diff"),
            ("Enter", "На файле — его diff", "File diff in commit"),
            ("V", "Режим просмотра diff", "Change diff view"),
            ("L", "Загрузить весь diff", "Load remaining diff"),
            ("N / Shift+N", "Совпадения в diff", "Diff matches"),
            ("[ ]", "Файлы в diff", "Files in diff"),
            ("Space", "Истории · ← →", "Stories · ← →"),
            ("R", "Сканировать Git", "Rescan Git"),
            ("U", "Обновления", "Updates"),
            ("I", "Источники данных", "Data sources"),
            ("S", "Настройки", "Settings"),
            ("L", "Язык в настройках", "Settings language"),
            ("/", "Поиск в списке", "Search in list"),
            ("PgUp / PgDn", "По 10 строк", "Jump 10 rows"),
            ("Home / End", "В начало / конец", "First / last row"),
            ("? H F1", "Справка", "Help"),
            ("Q / Ctrl+C", "Выйти", "Quit"),
        ] {
            menu.add(format!("{key:<17}{}", self.t(ru, en)), Cmd::Info);
        }
    }

    fn project_detail(&self, menu: &mut Dialog, index: usize) {
        let snapshot = &self.data[index];
        menu.title = self.project(index);

        let projects = &self.report.projects;
        let entry = projects.iter().find(|&&(repo, _)| repo == index);
        let count = entry.map_or(0, |&(_, total)| total);
        let share = 100.0 * count as f64 / self.report.rows.len().max(1) as f64;
        let label = self.t("Коммиты", "Commits");
        menu.add(
            format!("{label}  {count}  ·  {share:.1}%"),
            Cmd::Go(Page::Commits(Subset::Project(index))),
        );

        let scope = Scope::Repo(snapshot.repo.common.clone());
        menu.add(
            self.t("Фильтровать по репозиторию", "Filter by repository"),
            Cmd::Scope(scope),
        );

        let mut dates = self
            .report
            .rows
            .iter()
            .filter(|(repo, _)| *repo == index)
            .map(|&(_, commit)| date(snapshot.commits[commit].time).date());
        if let Some(last) = dates.next() {
            let first = dates.next_back().unwrap_or(last);
            menu.add(format!("{first} — {last}"), Cmd::Info);
        }

        for path in &snapshot.repo.paths {
            menu.add(choices::short_path(path), Cmd::Info);
        }
    }

    fn event_detail(&self, menu: &mut Dialog, index: usize) {
        menu.title = self.t("Локальное действие", "Local action").into();
        let Some(&(repo, event)) = self.report.events.get(index) else {
            return;
        };

        let event = &self.data[repo].events[event];
        let action = match event.kind {
            Action::Checkout => "checkout",
            Action::Rebase => "rebase",
            Action::Reset => "reset",
        };
        let time = date(event.time).strftime("%F %T");

        menu.add(self.project(repo), Cmd::Go(Page::Project(repo)));
        menu.add(format!("{time}  ·  {action}"), Cmd::Info);
        menu.add(event.email.clone(), Cmd::Info);
        menu.add(choices::short_path(&event.worktree), Cmd::Info);
    }

    fn weekday_name(&self, day: usize) -> &'static str {
        if self.settings.english {
            [
                "Monday",
                "Tuesday",
                "Wednesday",
                "Thursday",
                "Friday",
                "Saturday",
                "Sunday",
            ][day]
        } else {
            [
                "Понедельник",
                "Вторник",
                "Среда",
                "Четверг",
                "Пятница",
                "Суббота",
                "Воскресенье",
            ][day]
        }
    }

    fn ranking(&self, menu: &mut Dialog, metric: Metric) {
        match metric {
            Metric::Languages => self.rank_languages(menu),
            Metric::Files => self.rank_files(menu),
            Metric::Sizes => self.rank_commits(menu),
            Metric::Hours => {
                menu.title = self.t("Коммиты по часам", "Commits by hour").into();
                rank_counts(menu, &self.report.hours, |hour| {
                    (format!("{hour:02}:00–{hour:02}:59"), Subset::Hour(hour))
                });
            }
            Metric::Weekdays => {
                menu.title = self
                    .t("Коммиты по дням недели", "Commits by weekday")
                    .into();
                rank_counts(menu, &self.report.weekdays, |day| {
                    (self.weekday_name(day).into(), Subset::Weekday(day))
                });
            }
            Metric::PeakDays => {
                menu.title = self.t("Самые активные дни", "Most active days").into();
                let mut days: Vec<_> = self.report.days.iter().collect();
                days.sort_by_key(|&(_, count)| Reverse(*count));

                for (&day, count) in days {
                    let page = Page::Commits(Subset::Day(day));
                    menu.add(format!("{count:>6}  {day}"), Cmd::Go(page));
                }
            }
        }
    }

    fn rank_languages(&self, menu: &mut Dialog) {
        menu.title = self
            .t("Языки · добавлено + удалено", "Languages · added + deleted")
            .into();
        let total = (self.report.added + self.report.deleted).max(1) as f64;

        for (language, lines) in &self.report.languages {
            let label = if language == "Other" {
                self.t("Другие", "Other")
            } else {
                language
            };
            let percent = *lines as f64 * 100.0 / total;
            let page = Page::Commits(Subset::Language(language.clone()));
            menu.add(
                format!("{lines:>8}  {percent:>5.1}%  {label}"),
                Cmd::Go(page),
            );
        }
    }

    fn rank_files(&self, menu: &mut Dialog) {
        menu.title = self
            .t("Файлы · число коммитов", "Files · commit count")
            .into();

        for (repo, path, count) in &self.report.files {
            let page = Page::Commits(Subset::File(*repo, path.clone()));
            let label = format!("{count:>6}  {} / {path}", self.project(*repo));
            menu.add(label, Cmd::Go(page));
        }
    }

    fn rank_commits(&self, menu: &mut Dialog) {
        menu.title = self
            .t("Крупнейшие коммиты · строки", "Largest commits · lines")
            .into();
        let mut sizes: Vec<_> = self.report.sizes.iter().zip(&self.report.rows).collect();
        sizes.sort_by_key(|&(size, _)| Reverse(*size));

        for (size, &(repo, commit)) in sizes {
            let label = self.commit_label(repo, commit);
            menu.add(
                format!("{size:>8}  {label}"),
                Cmd::Go(Page::Commit(repo, commit)),
            );
        }
    }

    fn commit_label(&self, repo: usize, index: usize) -> String {
        let commit = &self.data[repo].commits[index];
        let time = date(commit.time).strftime("%F %H:%M");
        let project = self.project(repo);

        format!("{time}  {:.9}  {project}  {}", commit.oid, commit.email)
    }

    fn commits(&self, menu: &mut Dialog, subset: Subset) {
        let title = match &subset {
            Subset::All => self.t("Коммиты", "Commits").into(),
            Subset::Project(repo) => self.project(*repo),
            Subset::Day(day) => day.to_string(),
            Subset::Range(span) => format!("{} – {}", span.start, span.end),
            Subset::File(_, path) | Subset::Language(path) => path.clone(),
            Subset::Hour(hour) => format!("{hour:02}:00–{hour:02}:59"),
            Subset::Weekday(day) => self.weekday_name(*day).into(),
        };

        for &(repo, index) in &self.report.rows {
            let commit = &self.data[repo].commits[index];
            if !subset.matches(repo, commit, &self.filter) {
                continue;
            }

            let label = self.commit_label(repo, index);
            menu.add(label, Cmd::Go(Page::Commit(repo, index)));
        }
        menu.title = format!("{title} · {}", menu.items.len());
    }

    fn commit_detail(&self, menu: &mut Dialog, repo: usize, index: usize) {
        let commit = &self.data[repo].commits[index];
        menu.title = format!("{} · {:.9}", self.project(repo), commit.oid);
        menu.hint = self
            .t(
                "[D] Весь diff   [Enter] На файле — его diff",
                "[D] Full diff   [Enter] File diff",
            )
            .into();

        let path = self.repo_path(repo);
        let subject = path
            .and_then(|path| git::subject(path, &commit.oid))
            .filter(|text| !text.is_empty())
            .unwrap_or_else(|| self.t("Заголовок недоступен", "Subject unavailable").into());
        let time = date(commit.time).strftime("%F %T");

        menu.add(subject, Cmd::Diff(repo, index, None));
        menu.add(format!("{time}  {}", commit.email), Cmd::Info);
        menu.add(commit.oid.clone(), Cmd::Info);
        if let Some(path) = path {
            menu.add(choices::short_path(path), Cmd::Info);
        }

        let mut hidden = 0;
        for (file_index, file) in commit.files.iter().enumerate() {
            if !stats::include_file(&file.path, self.filter.all_files) {
                hidden += 1;
                continue;
            }

            let size = if file.binary {
                self.t("двоичный", "binary").to_string()
            } else {
                format!("+{} −{}", file.added, file.deleted)
            };
            let label = format!("{size:>12}  {}", file.path);
            menu.add(label, Cmd::Diff(repo, index, Some(file_index)));
        }

        if hidden > 0 {
            let label = self.t("Скрыто фильтром", "Hidden by filter");
            menu.add(format!("{label}  {hidden}"), Cmd::Info);
        }
    }
}

fn rank_counts(menu: &mut Dialog, counts: &[usize], item: impl Fn(usize) -> (String, Subset)) {
    let mut ranked: Vec<_> = counts
        .iter()
        .copied()
        .enumerate()
        .filter(|&(_, n)| n > 0)
        .collect();
    ranked.sort_by_key(|&(_, count)| Reverse(count));

    for (index, count) in ranked {
        let (label, subset) = item(index);
        menu.add(
            format!("{count:>6}  {label}"),
            Cmd::Go(Page::Commits(subset)),
        );
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn rankings_open_the_right_commit_even_with_a_newer_hidden_change() {
        let mut app = App::isolated();

        let commit = |path: &str, time: i64| Commit {
            oid: time.to_string(),
            time,
            files: vec![Change {
                path: path.into(),
                added: 5,
                ..Change::default()
            }],
            ..Commit::default()
        };

        app.data = vec![Snapshot {
            commits: vec![commit("vendor/lib.rs", 101), commit("lib.rs", 100)].into(),
            ..Snapshot::default()
        }];
        app.author = Author::All;
        app.filter.period = Period::All;
        app.recalculate(true);

        for metric in crate::app::METRICS {
            app.menus.clear();
            app.open(Page::Analysis(metric));
            app.menu_key(KeyCode::Enter);

            // Sizes opens a commit directly. Other rankings open a filtered list.
            if metric != Metric::Sizes {
                let filters_files = matches!(metric, Metric::Languages | Metric::Files);
                let expected = if filters_files { 1 } else { 2 };
                let count = app.menus.last().unwrap().lines().count();
                assert_eq!(count, expected);

                app.menu_key(KeyCode::End);
                app.menu_key(KeyCode::Enter);
            }

            assert!(matches!(app.menus.last().unwrap().page, Page::Commit(0, 1)));
        }
    }
}
