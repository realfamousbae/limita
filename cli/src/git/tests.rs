use super::*;
use crate::model::Action;
use tempfile::tempdir;

mod viewer;

const AUTHOR: &str = "author@example.invalid";
const ACTOR: &str = "actor@example.invalid";
const AUTHOR_TIME: i64 = 1_700_000_000;
const ACTOR_TIME: i64 = 1_710_000_000;

fn fixture(path: &Path, args: &[&str]) -> String {
    let no_config = if cfg!(windows) { "NUL" } else { "/dev/null" };
    let result = git(path)
        .env("GIT_CONFIG_NOSYSTEM", "1")
        .env("GIT_CONFIG_GLOBAL", no_config)
        .env("GIT_AUTHOR_NAME", "Test Author")
        .env("GIT_AUTHOR_EMAIL", AUTHOR)
        .env("GIT_AUTHOR_DATE", format!("{AUTHOR_TIME} +0300"))
        .env("GIT_COMMITTER_NAME", "Test Actor")
        .env("GIT_COMMITTER_EMAIL", ACTOR)
        .env("GIT_COMMITTER_DATE", format!("{ACTOR_TIME} +0300"))
        .args(args)
        .stderr(Stdio::piped())
        .output()
        .unwrap();

    assert!(
        result.status.success(),
        "Fixture: {:?}",
        text(&result.stderr)
    );
    text(result.stdout.trim_ascii())
}

fn init(path: &Path) {
    fs::create_dir_all(path).unwrap();
    fixture(path, &["init", "--template=", "-b", "main"]);
    fixture(path, &["config", "--local", "user.email", ACTOR]);
}

fn commit_tree(path: &Path, parents: &[&str], message: &str) -> String {
    fixture(path, &["add", "-A"]);
    let tree = fixture(path, &["write-tree"]);

    let mut args = vec!["commit-tree", &tree, "-m", message];
    for parent in parents {
        args.extend(["-p", parent]);
    }

    fixture(path, &args)
}

fn update(path: &Path, oid: &str, action: &str) {
    fixture(
        path,
        &["update-ref", "--create-reflog", "-m", action, "HEAD", oid],
    );
}

fn discover_one(path: &Path) -> Repo {
    let (mut repos, errors) = discover(&[path.to_owned()], &[]);
    assert_eq!((repos.len(), errors), (1, 0));
    repos.pop().unwrap()
}

#[test]
fn nested_roots_exclusions_and_worktree_aliases() {
    let tmp = tempdir().unwrap();
    let base = tmp.path().canonicalize().unwrap();

    let repo = base.join("project");
    init(&repo);
    let first = commit_tree(&repo, &[], "first");
    update(&repo, &first, "initial");

    let linked = base.join("linked tree");
    fixture(
        &repo,
        &["worktree", "add", "--detach", "../linked tree", &first],
    );
    let detached = commit_tree(&linked, &[&first], "detached");
    update(&linked, &detached, "reset: detached");

    let skipped = base.join("node_modules");
    let excluded = base.join("excluded");
    init(&repo.join("child"));
    init(&skipped.join("ignored"));
    init(&excluded);
    #[cfg(unix)]
    std::os::unix::fs::symlink(&base, repo.join("cycle")).unwrap();

    let (repos, errors) = discover(&[base.clone(), repo.clone()], &[excluded]);
    assert_eq!((repos.len(), errors), (2, 0));
    let parent = repos.iter().find(|r| r.paths.contains(&repo)).unwrap();
    assert_eq!(parent.paths, [linked.clone(), repo]);
    assert_eq!(parent.emails, [ACTOR]);

    let snapshot = scan(parent, None).unwrap();
    assert!(!snapshot.partial);
    assert_eq!(snapshot.commits.len(), 2);
    let reset_in_linked_tree = snapshot
        .events
        .iter()
        .any(|event| event.worktree == linked && event.kind == Action::Reset);
    assert!(reset_in_linked_tree);

    assert_eq!(discover(&[skipped], &[]).0.len(), 1);
    assert_eq!(discover(&[base.join("missing")], &[]).1, 1);
}

#[test]
fn numstat_author_date_merge_and_subject_privacy() {
    let tmp = tempdir().unwrap();
    let path = tmp.path();
    init(path);
    let repo = discover_one(path);
    assert!(scan(&repo, None).unwrap().commits.is_empty());

    fs::write(path.join("one.rs"), "one\ntwo\n").unwrap();
    fs::write(path.join("image.bin"), b"\0\x01").unwrap();
    let first = commit_tree(path, &[], "private TITLE-SENTINEL \x1b[2J title");
    update(path, &first, "initial");
    let empty = commit_tree(path, &[&first], "empty");

    let dest = if cfg!(windows) {
        "a b c.rs"
    } else {
        "a\tb\nc.rs"
    };
    fs::rename(path.join("one.rs"), path.join(dest)).unwrap();
    let renamed = commit_tree(path, &[&first], "rename");

    fs::write(path.join("merge.rs"), "merge\n").unwrap();
    let merge = commit_tree(path, &[&renamed, &empty], "merge");
    update(path, &merge, "merge: REFLOG-SENTINEL");
    fixture(path, &["config", "--local", "log.showSignature", "true"]);

    let snapshot = scan(&repo, None).unwrap();
    assert!(!snapshot.partial);
    assert_eq!(snapshot.commits.len(), 4);

    let find = |id: &str| {
        snapshot
            .commits
            .iter()
            .find(|commit| commit.oid == id)
            .unwrap()
    };
    let root = find(&first);
    assert_eq!(root.email, AUTHOR);
    assert_eq!(root.time, AUTHOR_TIME);
    assert_eq!(root.files.len(), 2);
    assert!(root.files.iter().any(|f| f.binary && f.added == 0));
    assert!(
        root.files
            .iter()
            .any(|f| f.path == "one.rs" && f.added == 2)
    );

    assert!(find(&empty).files.is_empty());
    let merged = find(&merge);
    assert!(merged.merge);
    assert!(merged.files.is_empty());

    let changes = &find(&renamed).files;
    assert_eq!(changes.len(), 1);
    let expected = if cfg!(windows) { dest } else { "a�b�c.rs" };
    assert_eq!(changes[0].path, expected);
    assert_eq!(changes[0].added + changes[0].deleted, 0);

    let persisted = serde_json::to_string(&snapshot).unwrap();
    assert!(!persisted.contains("-SENTINEL"));
    assert_eq!(
        subject(path, &first).unwrap(),
        "private TITLE-SENTINEL �[2J title"
    );
    assert!(subject(path, "--all").is_none());
}

#[test]
fn incremental_history_reflog_and_ref_deletion() {
    let tmp = tempdir().unwrap();
    let path = tmp.path();
    init(path);
    let first = commit_tree(path, &[], "first");
    update(path, &first, "initial");
    let repo = discover_one(path);
    let mut old = scan(&repo, None).unwrap();
    assert_eq!(old.reflog_range, Some((ACTOR_TIME, ACTOR_TIME)));
    assert!(old.events.is_empty());
    std::sync::Arc::make_mut(&mut old.commits)[0].email = "sentinel".into();

    fs::write(path.join("x"), "test\n").unwrap();
    let next = commit_tree(path, &[&first], "next");
    update(path, &next, "checkout: moving from x to y");

    let incremental = scan(&repo, Some(&old)).unwrap();
    assert_eq!(incremental.commits.len(), 2);
    assert!(incremental.commits.iter().any(|c| c.email == "sentinel"));
    assert_eq!(incremental.events.len(), 1);
    assert_eq!(incremental.events[0].email, ACTOR);

    update(path, &first, "rebase (start): example");
    update(path, &next, "rebase (finish): example");
    let cached = scan(&repo, Some(&incremental)).unwrap();
    assert_eq!(cached.signature, incremental.signature);
    let rebases = cached
        .events
        .iter()
        .filter(|event| event.kind == Action::Rebase);
    assert_eq!(rebases.count(), 1);

    update(path, &first, "reset: example");
    fixture(path, &["update-ref", "refs/remotes/origin/other", &next]);
    fixture(path, &["update-ref", "refs/tags/other", &next]);
    assert_eq!(scan(&repo, None).unwrap().commits.len(), 2);

    fixture(path, &["update-ref", "-d", "refs/remotes/origin/other"]);
    fixture(path, &["update-ref", "-d", "refs/tags/other"]);
    fixture(path, &["update-ref", "refs/stash", &next]);

    let rewritten = scan(&repo, Some(&cached)).unwrap();
    assert_eq!(rewritten.commits.len(), 1);
    assert_eq!(rewritten.commits[0].oid, first);
    assert!(rewritten.events.iter().any(|e| e.kind == Action::Reset));
}

#[test]
fn shallow_boundary_is_not_a_full_tree_addition() {
    let tmp = tempdir().unwrap();
    let path = tmp.path();
    init(path);

    fs::write(path.join("x"), "already there\n").unwrap();
    let first = commit_tree(path, &[], "old");
    let boundary = commit_tree(path, &[&first], "boundary");
    update(path, &boundary, "initial");
    fs::write(path.join(".git/shallow"), format!("{boundary}\n")).unwrap();

    let snapshot = scan(&discover_one(path), None).unwrap();
    assert!(snapshot.partial);
    assert_eq!(snapshot.commits.len(), 1);
    assert!(snapshot.commits[0].files.is_empty());
}

#[test]
fn configured_diff_helpers_and_colors_do_not_affect_counts() {
    let tmp = tempdir().unwrap();
    let path = tmp.path();
    init(path);

    fs::write(path.join(".gitattributes"), "*.rs diff=external\n").unwrap();
    fs::write(path.join("one.rs"), "text\n").unwrap();
    let first = commit_tree(path, &[], "title");
    update(path, &first, "initial");

    for (name, value) in [
        ("color.diff", "always"),
        ("color.ui", "always"),
        ("diff.external", "false"),
        ("diff.external.command", "false"),
        ("diff.external.textconv", "false"),
        ("core.pager", "false"),
        ("log.showRoot", "false"),
    ] {
        fixture(path, &["config", "--local", name, value]);
    }

    let snapshot = scan(&discover_one(path), None).unwrap();
    assert!(!snapshot.partial);
    let changes = &snapshot.commits[0].files;
    assert!(
        changes
            .iter()
            .any(|file| file.path == "one.rs" && file.added == 1)
    );
    assert_eq!(subject(path, &first).as_deref(), Some("title"));
}

#[test]
fn missing_blob_preserves_commit_metadata_and_retries_later() {
    let tmp = tempdir().unwrap();
    let path = tmp.path();
    init(path);

    fs::write(path.join("file"), "text\n").unwrap();
    let first = commit_tree(path, &[], "title");
    update(path, &first, "initial");

    let blob = fixture(path, &["rev-parse", "HEAD:file"]);
    let object = path.join(".git/objects").join(&blob[..2]).join(&blob[2..]);
    let aside = path.join("aside");
    fs::rename(&object, &aside).unwrap();

    let repo = discover_one(path);
    let broken = scan(&repo, None).unwrap();
    assert!(broken.partial && broken.commits[0].files.is_empty());
    assert_eq!(broken.commits[0].oid, first);

    fs::rename(&aside, &object).unwrap();
    let complete = scan(&repo, Some(&broken)).unwrap();
    assert!(!complete.partial);
    assert_eq!(complete.commits[0].files[0].added, 1);
}

const REFS: [&str; 5] = ["--branches", "--remotes", "--tags", "HEAD", "--"];

fn repository_state(path: &Path) -> Vec<u8> {
    let mut digest = Sha256::new();
    digest.update(output(git(path).arg("for-each-ref")).unwrap());

    for file in ["HEAD", "config", "index", "logs/HEAD", "FETCH_HEAD"] {
        if let Ok(bytes) = fs::read(path.join(".git").join(file)) {
            digest.update(bytes);
        }
    }
    digest.finalize().to_vec()
}

fn git_count(path: &Path, kind: &str) -> usize {
    let mut command = git(path);
    command.args(["rev-list", "--count", kind]).args(REFS);
    let bytes = output(&mut command).unwrap();
    text(bytes.trim_ascii()).parse().unwrap()
}

fn shortstat_total(summary: &str, category: &str) -> u64 {
    summary
        .lines()
        .flat_map(|line| line.split(','))
        .filter(|field| field.contains(category))
        .map(|field| {
            let count = field.split_whitespace().next().unwrap();
            count.parse::<u64>().unwrap()
        })
        .sum()
}

fn assert_line_totals(path: &Path, snapshot: &Snapshot) {
    let mut command = git(path);
    command
        .args([
            "log",
            "--no-merges",
            "--no-ext-diff",
            "--no-textconv",
            "--no-notes",
            "--root",
            "--find-renames=50%",
            "--format=",
            "--shortstat",
        ])
        .args(REFS);

    let bytes = output(&mut command).unwrap();
    let summary = String::from_utf8_lossy(&bytes);
    let changes = snapshot.commits.iter().flat_map(|commit| &commit.files);
    let added = changes.clone().map(|file| file.added).sum::<u64>();
    let deleted = changes.map(|file| file.deleted).sum::<u64>();

    assert_eq!(added, shortstat_total(&summary, "insertion"));
    assert_eq!(deleted, shortstat_total(&summary, "deletion"));
}

// Explicit opt-in only. Never print refs, paths, identities or messages.
#[test]
#[ignore = "set LCOMMIT_SMOKE_REPOS to a path list of complete working repositories"]
fn local_repository_smoke() {
    let paths = std::env::var_os("LCOMMIT_SMOKE_REPOS").unwrap();
    for path in std::env::split_paths(&paths) {
        let path = path.canonicalize().unwrap();
        let before = repository_state(&path);

        let (mut repos, _) = discover(std::slice::from_ref(&path), &[]);
        let repo = repos
            .iter_mut()
            .find(|repo| repo.paths.contains(&path))
            .unwrap();
        repo.paths = vec![path.clone()];

        let snapshot = scan(repo, None).unwrap();
        let cached = scan(repo, Some(&snapshot)).unwrap();
        assert!(!snapshot.partial && !cached.partial);

        for current in [&snapshot, &cached] {
            let merges = current.commits.iter().filter(|commit| commit.merge).count();
            assert_eq!(merges, git_count(&path, "--merges"));
            assert_eq!(
                current.commits.len() - merges,
                git_count(&path, "--no-merges")
            );
        }

        assert_line_totals(&path, &snapshot);
        assert!(before == repository_state(&path));
    }
}
