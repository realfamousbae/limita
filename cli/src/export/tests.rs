use super::*;
use crate::model::{Change, Commit, Profile, Repo};
use std::fs;
use std::process::Command;
use zeroize::Zeroizing;

const ME: &str = "me@example.invalid";

fn key(_: bool) -> Result<Zeroizing<Vec<u8>>, ()> {
    Ok(Zeroizing::new(vec![7; 32]))
}

fn mine(roots: Vec<PathBuf>) -> Settings {
    Settings {
        roots,
        profiles: vec![Profile {
            emails: vec![ME.into()],
            ..Profile::default()
        }],
        ..Settings::default()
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

fn commit(oid: &str, email: &str, days_ago: i64) -> Commit {
    let time = Zoned::now().checked_sub(days_ago.days()).unwrap();
    Commit {
        oid: oid.into(),
        email: email.into(),
        time: time.timestamp().as_second(),
        merge: false,
        files: vec![
            change("private-file.rs", 5, 2),
            change("node_modules/x.js", 900, 0),
        ],
    }
}

fn snapshot(path: &str, commits: Vec<Commit>) -> Snapshot {
    Snapshot {
        repo: Repo {
            common: Path::new(path).join(".git"),
            paths: vec![path.into()],
            emails: vec![],
        },
        commits: commits.into(),
        ..Snapshot::default()
    }
}

#[test]
fn counts_own_commits_once_and_leaves_private_data_out() {
    let merge = Commit {
        merge: true,
        ..commit("m", ME, 0)
    };
    let data = [
        snapshot(
            "/secret-a/app",
            vec![
                commit("1", ME, 0),
                commit("2", "other@example.invalid", 0),
                commit("old", ME, WEEKS * 7),
                merge,
            ],
        ),
        snapshot(
            "/secret-b/app",
            vec![commit("1", ME, 0), commit("3", ME, 1)],
        ),
        snapshot("/secret-c/idle", vec![]),
    ];

    let summary = summarize(&mine(vec![]), &data, &[], false);
    let today = Zoned::now().date();
    let one = Totals {
        commits: 1,
        added: 5,
        deleted: 2,
    };
    assert_eq!(summary.days.len(), 2);
    assert_eq!(summary.days[&today], one);

    let names: Vec<_> = summary.projects.iter().map(|p| p.name.as_str()).collect();
    assert_eq!(names, ["app", "app (2)"]);
    assert_eq!(summary.projects[1].days[&today.yesterday().unwrap()], one);

    let json = serde_json::to_string(&summary).unwrap();
    for private in ["secret", "example.invalid", "private-file"] {
        assert!(!json.contains(private), "{json}");
    }
}

#[test]
fn json_format_is_stable() {
    let day: Date = "2026-12-28".parse().unwrap();
    let days = Days::from([(
        day,
        Totals {
            commits: 7,
            added: 420,
            deleted: 95,
        },
    )]);
    let summary = Summary {
        version: VERSION,
        generated_at: whole_seconds("2026-12-28T11:00:00.75Z".parse().unwrap()),
        partial: false,
        days: days.clone(),
        projects: vec![Project {
            id: 0,
            name: "app".into(),
            days,
        }],
        directories: vec![Some(0), None],
    };

    let totals = r#"{"2026-12-28":{"commits":7,"added":420,"deleted":95}}"#;
    let expected = format!(
        r#"{{"version":1,"generatedAt":"2026-12-28T11:00:00Z","partial":false,"days":{totals},"projects":[{{"id":0,"name":"app","days":{totals}}}],"directories":[0,null]}}"#
    );
    assert_eq!(serde_json::to_string(&summary).unwrap(), expected);
}

#[test]
fn generated_names_do_not_clash_with_real_ones() {
    let data = [
        snapshot("/a/app", vec![]),
        snapshot("/b/app", vec![]),
        snapshot("/c/app (2)", vec![]),
        snapshot("/d/app", vec![]),
    ];
    let projects = (0..data.len()).map(|id| (id, Days::new())).collect();
    let names: Vec<_> = named(projects, &data)
        .into_iter()
        .map(|project| project.name)
        .collect();
    assert_eq!(names, ["app", "app (3)", "app (2)", "app (4)"]);
}

#[test]
fn directories_go_to_the_innermost_project() {
    let tmp = tempfile::tempdir().unwrap();
    let base = tmp.path().canonicalize().unwrap();
    let outer = base.join("outer");
    let inner = outer.join("inner");
    fs::create_dir_all(&inner).unwrap();

    let data = [
        snapshot(outer.to_str().unwrap(), vec![]),
        snapshot(inner.to_str().unwrap(), vec![]),
    ];
    let request = [
        outer.join("src"),
        inner.join("removed/worktree"),
        base.join("outer-two"),
        "relative".into(),
        inner,
    ];
    let summary = summarize(&mine(vec![]), &data, &request, false);
    assert_eq!(summary.directories, [Some(0), Some(1), None, None, Some(1)]);
    assert_eq!(summary.projects.len(), 2);

    #[cfg(unix)]
    {
        let link = base.join("link");
        std::os::unix::fs::symlink(&outer, &link).unwrap();
        assert_eq!(owner(&link.join("gone"), &data), Some(0));
    }
}

fn git(path: &Path, args: &[&str]) {
    let status = Command::new("git")
        .current_dir(path)
        .env("GIT_CONFIG_NOSYSTEM", "1")
        .args(["-c", "user.name=Me", "-c"])
        .arg(format!("user.email={ME}"))
        .args(["-c", "commit.gpgsign=false"])
        .args(args)
        .output()
        .unwrap()
        .status;
    assert!(status.success(), "{args:?}");
}

#[test]
fn scans_real_repositories_and_worktrees_outside_the_roots() {
    let tmp = tempfile::tempdir().unwrap();
    let base = tmp.path().canonicalize().unwrap();
    let repo = base.join("projects/app");
    let linked = base.join("elsewhere/linked");
    fs::create_dir_all(&repo).unwrap();
    git(&repo, &["init", "-q", "--template=", "-b", "main"]);
    fs::write(repo.join("one.rs"), "one\ntwo\n").unwrap();
    git(&repo, &["add", "-A"]);
    git(&repo, &["commit", "-q", "-m", "title"]);
    git(
        &repo,
        &[
            "worktree",
            "add",
            "-q",
            "--detach",
            // Relative: Git does not take the canonical paths of Windows as arguments.
            "../../elsewhere/linked",
        ],
    );

    let settings = mine(vec![base.join("projects")]);
    let summary = export(&settings, &[], &[linked, base.clone()]);
    assert!(!summary.partial);
    assert_eq!(summary.projects.len(), 1);
    assert_eq!(summary.directories, [Some(0), None]);

    let totals = summary.days.values().next().unwrap();
    assert_eq!((totals.commits, totals.added), (1, 2));

    let missing = mine(vec![base.join("missing")]);
    assert!(export(&missing, &[], &[]).partial);
}

#[test]
fn storage_states_have_distinct_failures() {
    let tmp = tempfile::tempdir().unwrap();
    let root = tmp.path().join("vault");
    let read = || saved_state(Vault::open_existing_at(&root, key));

    assert_eq!(read().unwrap_err(), Failure::NotConfigured);
    assert!(!root.exists());

    let mut session = Vault::open_at(&root, key).unwrap();
    session.save_settings(&Settings::default()).unwrap();
    assert_eq!(read().unwrap_err(), Failure::Unavailable);
    drop(session);
    assert_eq!(read().unwrap_err(), Failure::NotConfigured);

    let mut session = Vault::open_at(&root, key).unwrap();
    session.save_settings(&mine(vec!["/demo".into()])).unwrap();
    drop(session);
    let (settings, _) = read().unwrap();
    assert_eq!(settings.roots, [PathBuf::from("/demo")]);

    // The lock is free again while the export goes on to scan.
    assert!(Vault::open_at(&root, key).is_ok());
}

#[test]
fn reads_optional_directories() {
    assert!(parse_request(b" \n").unwrap().directories.is_empty());
    assert!(parse_request(b"{}").unwrap().directories.is_empty());
    let request = parse_request(br#"{"directories":["/a"]}"#).unwrap();
    assert_eq!(request.directories, [PathBuf::from("/a")]);
    assert_eq!(parse_request(b"nope").err(), Some(Failure::Input));
}
