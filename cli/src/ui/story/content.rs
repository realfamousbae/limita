use super::*;
use jiff::civil::Date;

pub(super) struct Chapter {
    pub heading: &'static str,
    pub number: String,
    pub unit: String,
    pub detail: String,
    pub note: String,
}

impl Chapter {
    pub fn for_slide(app: &App, index: usize, width: usize) -> Option<Self> {
        match index {
            0 => Some(summary(app)),
            1 => streak(app),
            2 => busiest_day(app),
            3 => peak_hour(app),
            4 => top_project(app, width),
            5 => Some(change_volume(app, width)),
            6 => ai_tokens(app),
            _ => None,
        }
    }
}

fn noun(app: &App, count: usize, ru: [&'static str; 3], en: [&'static str; 2]) -> &'static str {
    let form = match (count % 100, count % 10) {
        (11..=14, _) => 2,
        (_, 1) => 0,
        (_, 2..=4) => 1,
        _ => 2,
    };

    let english_form = usize::from(count != 1);
    app.t(ru[form], en[english_form])
}

fn commits(app: &App, count: usize) -> &'static str {
    noun(
        app,
        count,
        ["коммит", "коммита", "коммитов"],
        ["commit", "commits"],
    )
}

fn summary(app: &App) -> Chapter {
    let report = &app.report;
    let total = report.rows.len();
    let days = report.days.len();
    let projects = report.projects.len();

    let heading = match app.filter.period {
        Period::Day(_) => app.t("День в Git", "A day in Git"),
        Period::Week(_) => app.t("Неделя в Git", "A week in Git"),
        Period::Month(_) => app.t("Месяц в Git", "A month in Git"),
        Period::Quarter(_) => app.t("Квартал в Git", "A quarter in Git"),
        Period::Year(_) => app.t("Год в Git", "A year in Git"),
        _ => app.t("Итоги в Git", "Git recap"),
    };

    let days_unit = noun(
        app,
        days,
        ["активный день", "активных дня", "активных дней"],
        ["active day", "active days"],
    );
    let project_unit = noun(
        app,
        projects,
        ["проект", "проекта", "проектов"],
        ["project", "projects"],
    );
    let detail = format!(
        "{} {days_unit} / {} {project_unit}",
        number(days),
        number(projects)
    );

    let note = if let Some(previous) = report.previous {
        let label = app.t("За прошлый период —", "Previous period —");
        format!("{label} {} {}", number(previous), commits(app, previous))
    } else {
        let label = app.t("В среднем за активный день", "Average per active day");
        let average = total as f64 / days.max(1) as f64;
        format!("{label} {average:.1}")
    };

    Chapter {
        heading,
        number: total.to_string(),
        unit: commits(app, total).into(),
        detail,
        note,
    }
}

fn streak(app: &App) -> Option<Chapter> {
    let report = &app.report;
    let span = report.best_streak()?;
    let days = report.streak;

    let activity = report.days.range(span.start..=span.end);
    let count: usize = activity.map(|(_, count)| count).sum();
    let label = app.t("За эту серию —", "During this run —");
    let unit = noun(app, days, ["день", "дня", "дней"], ["day", "days"]);

    Some(Chapter {
        heading: app.t("Самая длинная серия", "Longest streak"),
        number: days.to_string(),
        unit: unit.into(),
        detail: date_range(span),
        note: format!("{label} {} {}", number(count), commits(app, count)),
    })
}

fn busiest_day(app: &App) -> Option<Chapter> {
    let (day, count) = app.report.peak_day()?;
    let weekday = app
        .report
        .weekdays
        .iter()
        .enumerate()
        .rev()
        .max_by_key(|(_, activity)| **activity)
        .map(|(index, _)| index)?;

    let label = app.t("Пик недели —", "Busiest weekday —");
    let weekday_name = weekday_name(app, weekday);

    Some(Chapter {
        heading: app.t("Рекорд одного дня", "Busiest day"),
        number: count.to_string(),
        unit: commits(app, count).into(),
        detail: long_date(app, day),
        note: format!("{label} {weekday_name}"),
    })
}

fn weekday_name(app: &App, index: usize) -> &'static str {
    const RU: [&str; 7] = [
        "понедельник",
        "вторник",
        "среда",
        "четверг",
        "пятница",
        "суббота",
        "воскресенье",
    ];
    const EN: [&str; 7] = [
        "Monday",
        "Tuesday",
        "Wednesday",
        "Thursday",
        "Friday",
        "Saturday",
        "Sunday",
    ];

    app.t(RU[index], EN[index])
}

fn ai_tokens(app: &App) -> Option<Chapter> {
    let usage = app.ai_usage()?;
    let (count, unit) = short_tokens(app, usage.tokens);
    let mut detail = vec![number(usage.tokens)];
    detail.extend(usage.model);
    if let Some(hour) = usage.peak_hour {
        detail.push(format!("{} {hour:02}:00", app.t("пик", "peak")));
    }

    let note = if usage.complete {
        app.t("Claude Code и Codex", "Claude Code and Codex")
    } else {
        app.t(
            "Сохранённая история, журналы ещё читаются",
            "Saved history, still reading the logs",
        )
    };
    Some(Chapter {
        heading: app.t("Работа с ИИ за тот же период", "AI use in the same period"),
        number: count,
        unit: unit.into(),
        detail: detail.join("   /   "),
        note: note.into(),
    })
}

/// "19,5" and "млрд токенов". A long row of digits before "million" is easy to misread, so
/// three are the most.
fn short_tokens(app: &App, tokens: u64) -> (String, &'static str) {
    let (size, unit) = match tokens {
        999_500_000.. => (1_000_000_000, app.t("млрд токенов", "billion tokens")),
        1_000_000.. => (1_000_000, app.t("млн токенов", "million tokens")),
        1_000.. => (1_000, app.t("тыс. токенов", "thousand tokens")),
        _ => return (tokens.to_string(), app.t("токенов", "tokens")),
    };

    let tenths = (tokens + size / 20) / (size / 10);
    let count = if tenths >= 1_000 || tenths.is_multiple_of(10) {
        ((tokens + size / 2) / size).to_string()
    } else {
        format!("{}{}{}", tenths / 10, app.t(",", "."), tenths % 10)
    };
    (count, unit)
}

fn long_date(app: &App, day: Date) -> String {
    if app.settings.english {
        return day.strftime("%B %-d, %Y").to_string();
    }

    const GENITIVE_MONTHS: [&str; 12] = [
        "января",
        "февраля",
        "марта",
        "апреля",
        "мая",
        "июня",
        "июля",
        "августа",
        "сентября",
        "октября",
        "ноября",
        "декабря",
    ];
    let month = GENITIVE_MONTHS[(day.month() - 1) as usize];
    format!("{} {month} {}", day.day(), day.year())
}

fn peak_hour(app: &App) -> Option<Chapter> {
    let report = &app.report;
    let hour = report.peak_hour()?;
    let count = report.hours[hour];
    let share = 100.0 * count as f64 / report.rows.len() as f64;

    let overnight = report.hours[22..].iter().chain(&report.hours[..6]);
    let night_count: usize = overnight.sum();
    let night_label = commits(app, night_count);

    Some(Chapter {
        heading: app.t("Пиковый час по местному времени", "Peak hour in local time"),
        number: format!("{hour:02}:00"),
        unit: format!(
            "{} {}   /   {share:.1}%",
            number(count),
            commits(app, count)
        ),
        detail: app
            .t(
                "Сколько коммитов пришлось на ночь?",
                "How many commits were made overnight?",
            )
            .into(),
        note: format!("22:00 – 05:59   /   {} {night_label}", number(night_count)),
    })
}

fn top_project(app: &App, width: usize) -> Option<Chapter> {
    let &(repo, count) = app.report.projects.first()?;
    let total = app.report.rows.len();
    let share = 100.0 * count as f64 / total as f64;

    let project_commits = format!("{} {}", number(count), commits(app, count));
    let total_commits = format!("{} {}", number(total), app.t("всего", "in total"));

    Some(Chapter {
        heading: app.t("Главный проект", "Top project"),
        number: format!("{share:.0}%"),
        unit: app.project(repo),
        detail: format!("{project_commits} / {total_commits}"),
        note: project_note(app, width),
    })
}

fn project_note(app: &App, width: usize) -> String {
    if let Some(&(runner_up, count)) = app.report.projects.get(1) {
        let prefix = app.t("Следом — ", "Next up — ");
        let suffix = format!(" / {} {}", number(count), commits(app, count));
        let room = width.saturating_sub(prefix.width() + suffix.width());
        let name = clip(&app.project(runner_up), room);
        return format!("{prefix}{name}{suffix}");
    }

    let Some((_, path, _)) = app.report.files.first() else {
        return app
            .t(
                "Вся активность в одном проекте",
                "All activity in one project",
            )
            .into();
    };

    let prefix = app.t("Частые правки в ", "Most edited file — ");
    let file = if prefix.width() + path.width() > width {
        path.rsplit('/').next().unwrap_or(path)
    } else {
        path
    };
    format!("{prefix}{file}")
}

fn change_volume(app: &App, width: usize) -> Chapter {
    let report = &app.report;
    let total = report.added + report.deleted;
    let units = noun(
        app,
        total as usize,
        ["изменённая строка", "изменённые строки", "изменённых строк"],
        ["line changed", "lines changed"],
    );

    let added = number(report.added);
    let deleted = number(report.deleted);
    let plus = app.t("добавлено", "added");
    let minus = app.t("удалено", "removed");
    let mut detail = format!("+{added} {plus}   /   −{deleted} {minus}");
    if detail.width() > width {
        detail = format!("+{added}  /  −{deleted}");
    }

    Chapter {
        heading: app.t("Масштаб изменений", "Change volume"),
        number: total.to_string(),
        unit: units.into(),
        detail,
        note: language_note(app, total),
    }
}

fn language_note(app: &App, total: u64) -> String {
    let Some((name, count)) = app.report.languages.first() else {
        return app
            .t("Нет изменений в текстовых файлах", "No text changes")
            .into();
    };

    let language = if name == "Other" {
        app.t("Другие", "Other")
    } else {
        name
    };
    let label = app.t("Лидер —", "Most changes —");
    let share = 100.0 * *count as f64 / total.max(1) as f64;

    format!("{label} {language}   /   {share:.1}%")
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn large_token_counts_stay_short() {
        let mut app = App::isolated();
        let mut check = |english: bool, tokens: u64, expected: &str| {
            app.settings.english = english;
            let (count, unit) = short_tokens(&app, tokens);
            assert_eq!(format!("{count} {unit}"), expected);
        };
        check(false, 19_466_300_000, "19,5 млрд токенов");
        check(true, 19_466_300_000, "19.5 billion tokens");
        check(false, 1_665_200_000, "1,7 млрд токенов");
        check(false, 999_600_000, "1 млрд токенов");
        check(false, 999_400_000, "999 млн токенов");
        check(false, 423_400_000, "423 млн токенов");
        check(false, 3_500_000, "3,5 млн токенов");
        check(false, 700, "700 токенов");
    }
}
