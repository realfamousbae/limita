use super::*;
use crate::model::{Action, Change, Commit, Event, Period};

fn date(s: &str) -> Date {
    s.parse().unwrap()
}

fn time(day: &str, hour: i8) -> i64 {
    let local = date(day).at(hour, 0, 0, 0);
    TimeZone::system().to_timestamp(local).unwrap().as_second()
}

fn filter(period: Period) -> Filter {
    Filter {
        period,
        scope: Scope::All,
        emails: Some(vec!["ME@example.org".into()]),
        all_files: false,
    }
}

fn snapshot(commits: Vec<Commit>) -> Snapshot {
    Snapshot {
        commits: commits.into(),
        ..Snapshot::default()
    }
}

fn commit(oid: &str, day: &str, hour: i8) -> Commit {
    Commit {
        oid: oid.into(),
        email: "me@example.org".into(),
        time: time(day, hour),
        ..Commit::default()
    }
}

fn change(path: &str, added: u64, deleted: u64) -> Change {
    Change {
        path: path.into(),
        added,
        deleted,
        binary: false,
    }
}

#[test]
fn calendar_periods_cross_years_and_leap_days() {
    let leap = date("2024-02-29");
    let week = Period::Week(date("2025-01-05")).span().unwrap();
    assert_eq!(week.start, date("2024-12-30"));
    assert_eq!(week.end, date("2025-01-05"));

    let year = Period::Year(leap).shift(-1).span().unwrap();
    assert_eq!(year.end, date("2023-12-31"));

    let quarter = Period::Quarter(leap).shift(-1).span().unwrap();
    assert_eq!(quarter.start, date("2023-10-01"));
    assert_eq!(quarter.end, date("2023-12-31"));

    let march = Period::Month(date("2024-03-31"));
    let february = march.shift(-1).span().unwrap();
    assert_eq!(february.end, leap);
    assert_eq!(Period::Day(leap).shift(1), Period::Day(date("2024-03-01")));

    let custom = Period::Custom(Span {
        start: leap,
        end: date("2024-03-02"),
    });
    assert_eq!(
        custom.shift(-1).span(),
        Some(Span {
            start: date("2024-02-26"),
            end: date("2024-02-28")
        })
    );
    assert_eq!(custom.shift(1).shift(-1), custom);

    assert_eq!(Period::All.shift(1).span(), None);
}

#[test]
fn calendar_edges_and_long_ranges_do_not_wrap() {
    let january = Period::Month(date("1700-01-31"));
    assert_eq!(january.shift(1), Period::Month(date("1700-02-28")));
    assert_eq!(january.shift(-1), Period::Month(date("1699-12-31")));

    let centuries = Period::Custom(Span {
        start: date("1700-01-01"),
        end: date("1999-12-31"),
    });
    assert_eq!(centuries.shift(1).span().unwrap().start, date("2000-01-01"));
    assert_eq!(centuries.shift(1).shift(-1), centuries);

    assert_eq!(Period::Week(Date::MIN).span().unwrap().start, Date::MIN);
    assert_eq!(Period::Week(Date::MAX).span().unwrap().end, Date::MAX);
    assert_eq!(Period::Quarter(Date::MAX).span().unwrap().end, Date::MAX);

    let last = Period::Year(Date::MAX);
    assert_eq!(last.shift(1), last);
    assert_eq!(last.shift(i32::MIN), last);
    assert_eq!(centuries.shift(i32::MAX), centuries);
}

#[test]
fn compare_local_noon_across_short_and_long_days() {
    let zone = TimeZone::posix("EST5EDT,M3.2.0,M11.1.0").unwrap();
    let noon = |day| zone.to_zoned(date(day).at(12, 0, 0, 0)).unwrap();

    for (previous, current, hours) in [
        ("2024-03-09", "2024-03-10", 23),
        ("2024-11-02", "2024-11-03", 25),
    ] {
        let before = noon(previous).timestamp().as_second();
        let now = noon(current);
        let today = now.timestamp().as_second();
        assert_eq!(today - before, hours * 3600);

        let commits = [before, before + 1, today, today + 1].map(|time| Commit {
            oid: time.to_string(),
            time,
            email: "me@example.org".into(),
            ..Commit::default()
        });
        let data = [snapshot(Vec::from(commits))];

        let query = filter(Period::Day(now.date()));
        let result = report_at(&data, &query, &now);
        assert_eq!(result.previous, Some(1));
        assert_eq!(result.rows, [(0, 2)]);
        assert_eq!(result.hours[12], 1);
    }
}

#[test]
fn current_month_compares_only_elapsed_local_time_and_skips_merges() {
    let data = [snapshot(vec![
        commit("a", "2024-02-10", 12),
        commit("b", "2024-02-10", 13),
        commit("c", "2024-02-29", 22),
        commit("d", "2024-03-01", 0),
        commit("e", "2024-03-10", 13),
        Commit {
            merge: true,
            ..commit("f", "2024-02-01", 9)
        },
        Commit {
            merge: true,
            ..commit("g", "2024-03-02", 9)
        },
    ])];

    let query = filter(Period::Month(date("2024-03-01")));
    let at_noon = |day| {
        let local = date(day).at(12, 0, 0, 0);
        let now = local.to_zoned(TimeZone::system()).unwrap();
        report_at(&data, &query, &now)
    };

    let result = at_noon("2024-03-10");
    assert_eq!(result.previous, Some(1));
    assert_eq!(result.rows, [(0, 3)]);
    assert_eq!(result.merges, 1);

    assert_eq!(at_noon("2024-03-31").previous, Some(3));
    assert_eq!(at_noon("2024-04-04").previous, Some(3));
}

#[test]
fn selected_clones_are_deduplicated_after_scope_and_actor_filters() {
    let clone = |path: &str| Snapshot {
        repo: Repo {
            common: format!("{path}/.git").into(),
            paths: vec![path.into()],
            ..Repo::default()
        },
        commits: vec![
            commit("shared", "2024-05-01", 9),
            Commit {
                email: "other@example.org".into(),
                ..commit("other", "2024-05-02", 9)
            },
        ]
        .into(),
        ..Snapshot::default()
    };
    let data = [clone("/projects-old/app"), clone("/projects/app")];

    let mut query = filter(Period::All);
    assert_eq!(report(&data, &query).rows, [(0, 0)]);

    query.scope = Scope::Folder("/projects".into());
    assert_eq!(report(&data, &query).rows, [(1, 0)]);

    query.scope = Scope::Repo("/projects-old/app/.git".into());
    query.emails = None;
    assert_eq!(report(&data, &query).rows, [(0, 1), (0, 0)]);

    query.emails = Some(Vec::new());
    let empty = report(&data, &query);
    assert_eq!(empty.previous, None);
    assert_eq!(empty.mean(), 0.);
    assert_eq!(empty.peak_day(), None);
    assert!(empty.rows.is_empty());
}

#[test]
fn ranks_files_by_repository_and_keeps_sizes_aligned_with_rows() {
    let added = Commit {
        files: vec![change("src/main.rs", 5, 2), change("Cargo.lock", 100, 0)],
        ..commit("a", "2024-02-28", 8)
    };
    let edited = Commit {
        files: vec![change("src/main.rs", 0, 4), change("web/app.ts", 2, 0)],
        ..commit("b", "2024-02-29", 8)
    };

    let image = Change {
        binary: true,
        ..change("a.png", 0, 0)
    };
    let binary = Commit {
        files: vec![image],
        ..commit("c", "2024-03-01", 18)
    };

    let other_project = Commit {
        files: vec![change("src/main.rs", 0, 1)],
        ..commit("d", "2024-03-01", 20)
    };
    let data = [
        snapshot(vec![added, edited, binary]),
        snapshot(vec![other_project]),
    ];

    let mut query = filter(Period::All);
    let result = report(&data, &query);

    assert_eq!(result.projects, [(0, 3), (1, 1)]);
    assert_eq!(result.peak_day(), Some((date("2024-03-01"), 2)));
    assert_eq!(result.streak, 3);
    assert_eq!(result.weekdays, [0, 0, 1, 1, 2, 0, 0]);
    assert_eq!(result.hours[8], 2);

    assert_eq!((result.added, result.deleted), (7, 7));
    assert_eq!(result.sizes, [1, 0, 6, 7]);
    assert_eq!(result.mean(), 3.5);
    assert_eq!(result.median, 3.5);

    assert_eq!(result.files[0], (0, "src/main.rs".into(), 2));
    assert!(result.files.contains(&(1, "src/main.rs".into(), 1)));
    assert!(result.files.contains(&(0, "a.png".into(), 1)));
    assert_eq!(
        result.languages,
        [("Rust".into(), 12), ("TypeScript".into(), 2)]
    );

    query.all_files = true;
    let all = report(&data, &query);
    assert_eq!(all.added, 107);
    assert_eq!(all.sizes, [1, 0, 6, 107]);
    assert_eq!(all.rows, result.rows);
}

#[test]
fn reflog_is_independent_and_scoped_by_actor_worktree_and_period() {
    let event = |day, hour, path: &str| Event {
        time: time(day, hour),
        email: "me@example.org".into(),
        kind: Action::Checkout,
        worktree: path.into(),
    };

    let data = [Snapshot {
        repo: Repo {
            paths: vec!["/src/a".into(), "/other/a".into()],
            ..Repo::default()
        },
        events: vec![
            event("2024-03-01", 9, "/src/a"),
            event("2024-03-01", 9, "/other/a"),
            event("2024-03-01", 10, "/src/a"),
            event("2024-02-29", 10, "/src/a"),
            Event {
                email: "them@example.org".into(),
                ..event("2024-03-01", 10, "/src/a")
            },
        ],
        ..Snapshot::default()
    }];

    let mut query = filter(Period::Day(date("2024-03-01")));
    query.scope = Scope::Folder("/src".into());
    let result = report(&data, &query);

    assert_eq!(result.events, [(0, 2), (0, 0)]);
    assert!(result.rows.is_empty());
    assert_eq!(result.streak, 0);
}
