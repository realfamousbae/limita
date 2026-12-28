use super::*;
use crate::git::text;
use std::fmt::Write;
use std::fs;
use std::time::Instant;
use tempfile::{TempDir, tempdir};

const PREVIEW_LINES: usize = 5_000;
const INITIAL_PATCH_HEADER: usize = 6;

fn fixture(root: &Path, args: &[&str]) -> String {
    let output = git(root)
        .env("GIT_CONFIG_NOSYSTEM", "1")
        .env(
            "GIT_CONFIG_GLOBAL",
            if cfg!(windows) { "NUL" } else { "/dev/null" },
        )
        .env("GIT_AUTHOR_NAME", "Fixture")
        .env("GIT_AUTHOR_EMAIL", "author@example.invalid")
        .env("GIT_COMMITTER_NAME", "Fixture")
        .env("GIT_COMMITTER_EMAIL", "committer@example.invalid")
        .args(args)
        .output()
        .unwrap();

    assert!(output.status.success());
    text(output.stdout.trim_ascii())
}

fn repo() -> TempDir {
    let tmp = tempdir().unwrap();
    fixture(tmp.path(), &["init", "--template=", "-b", "main"]);
    tmp
}

fn commit(root: &Path, parent: Option<&str>) -> String {
    fixture(root, &["add", "-A"]);
    let tree = fixture(root, &["write-tree"]);

    let mut args = vec!["commit-tree", &tree, "-m", "private subject"];
    if let Some(oid) = parent {
        args.extend(["-p", oid]);
    }

    let oid = fixture(root, &args);
    fixture(root, &["update-ref", "HEAD", &oid]);
    oid
}

fn lines_repo(line_count: usize) -> (TempDir, String) {
    let tmp = repo();
    let mut body = String::new();
    // A one-file initial patch has six header lines including the hunk.
    for i in 0..line_count - INITIAL_PATCH_HEADER {
        writeln!(&mut body, "line {i}").unwrap();
    }

    fs::write(tmp.path().join("file"), body).unwrap();
    let oid = commit(tmp.path(), None);
    (tmp, oid)
}

fn next(stream: &Stream) -> Update {
    let start = Instant::now();
    loop {
        if let Some(update) = stream.poll() {
            return update;
        }
        assert!(start.elapsed() < Duration::from_secs(8), "stuck stream");
        thread::sleep(Duration::from_millis(1));
    }
}

fn collect(stream: &Stream) -> Result<(Vec<String>, bool), Failure> {
    let mut lines = vec![];
    let mut paused = false;

    loop {
        match next(stream) {
            Update::Lines(batch) => {
                assert!((1..=MAX_BATCH_LINES).contains(&batch.len()));
                lines.extend(batch);
            }
            Update::Paused => {
                assert_eq!(lines.len(), PREVIEW_LINES);
                assert!(!paused);
                assert!(stream.poll().is_none());
                paused = true;
                stream.resume();
            }
            Update::Done => {
                return Ok((lines, paused));
            }
            Update::Failed(failure) => {
                return Err(failure);
            }
        }
    }
}

fn read(root: &Path, oid: &str, file: Option<&str>) -> Result<String, Failure> {
    let stream = Stream::start(root, oid, file, PREVIEW_LINES)?;
    let (lines, _) = collect(&stream)?;
    Ok(lines.join("\n"))
}

#[test]
fn exact_limit_one_confirmation_and_no_skipped_lines() {
    for line_count in [4_999, 5_000, 5_001, 100_013] {
        let (tmp, oid) = lines_repo(line_count);
        let stream = Stream::start(tmp.path(), &oid, None, PREVIEW_LINES).unwrap();
        stream.resume(); // Must not pre-approve a future pause.

        let (lines, paused) = collect(&stream).unwrap();
        assert_eq!(paused, line_count > PREVIEW_LINES);
        assert_eq!(lines.len(), line_count);
        assert_eq!(lines[0], "diff --git a/file b/file");

        for (i, line) in lines[INITIAL_PATCH_HEADER..].iter().enumerate() {
            assert_eq!(line, &format!("+line {i}"));
        }
    }
}

fn assert_reaped_on_drop(stream: Stream) {
    let process = Arc::clone(&stream.process);
    let (dropped, completion) = mpsc::channel();
    thread::spawn(move || {
        drop(stream);
        dropped.send(()).unwrap();
    });

    completion.recv_timeout(Duration::from_secs(3)).unwrap();
    let state = process.0.lock().unwrap();
    assert!(state.stopped && state.child.is_none());
}

#[test]
fn cancellation_reaps_git_during_pause_and_backpressure() {
    let (tmp, oid) = lines_repo(100_013);

    let paused = Stream::start(tmp.path(), &oid, None, 1).unwrap();
    assert!(matches!(next(&paused), Update::Lines(v) if v.len() == 1));
    assert!(matches!(next(&paused), Update::Paused));
    assert_reaped_on_drop(paused);

    let busy = Stream::start(tmp.path(), &oid, None, usize::MAX).unwrap();
    assert!(matches!(next(&busy), Update::Lines(_)));
    thread::sleep(Duration::from_millis(50));
    assert_reaped_on_drop(busy);

    let fresh = Stream::start(tmp.path(), &oid, None, PREVIEW_LINES).unwrap();
    assert_reaped_on_drop(fresh);
}

#[test]
fn cancellation_unblocks_a_reader_waiting_for_the_first_byte() {
    // Keep an input pipe open so Git cannot produce its first byte. Closing
    // the update channel alone would leave this reader stuck indefinitely.
    let tmp = repo();
    let root = tmp.path().to_owned();
    let process = Arc::new(Process::default());
    let worker_process = Arc::clone(&process);
    let (ready, started) = mpsc::channel();

    let worker = thread::spawn(move || {
        let mut command = git(&root);
        command
            .args(["hash-object", "--stdin"])
            .stdin(Stdio::piped());
        let _ = worker_process.run(&mut command, |reader| {
            ready.send(()).unwrap();
            io::copy(reader, &mut io::sink()).map_err(|_| Failure::Git)
        });
    });

    started.recv_timeout(Duration::from_secs(3)).unwrap();
    assert_reaped_on_drop(Stream {
        process,
        worker: Some(worker),
        updates: None,
        resume: None,
        phase: Cell::new(Phase::Reading),
    });
}

#[test]
fn unexpected_disconnect_reports_a_single_failure() {
    let (sender, updates) = mpsc::channel();
    let stream = Stream {
        process: Arc::default(),
        worker: None,
        updates: Some(updates),
        resume: None,
        phase: Cell::new(Phase::Reading),
    };

    assert!(stream.poll().is_none());
    drop(sender);

    assert!(matches!(stream.poll(), Some(Update::Failed(Failure::Git))));
    assert!(stream.poll().is_none());
}

#[test]
fn literal_paths_rename_deletion_and_binary() {
    let tmp = repo();
    let root = tmp.path();

    fs::write(root.join("file[1].txt"), "special\n").unwrap();
    fs::write(root.join("unrelated"), "never in a selected patch\n").unwrap();
    fs::write(root.join("old name"), "a\nb\nc\nd\ne\n").unwrap();
    fs::write(root.join("binary"), b"\0\x01\x02").unwrap();
    let initial = commit(root, None);

    let literal = read(root, &initial, Some("file[1].txt")).unwrap();
    assert!(literal.contains("+special"));
    assert!(!literal.contains("unrelated") && !literal.contains("private subject"));

    let binary = read(root, &initial, Some("binary")).unwrap();
    assert!(binary.contains("Binary files") && !binary.contains("GIT binary patch"));

    fs::rename(root.join("old name"), root.join("-new name")).unwrap();
    fs::write(root.join("-new name"), "a\nb\nnew\nc\nd\ne\n").unwrap();
    fs::remove_file(root.join("file[1].txt")).unwrap();
    let second = commit(root, Some(&initial));

    let renamed = read(root, &second, Some("-new name")).unwrap();
    assert_eq!(renamed, read(root, &second, Some("old name")).unwrap());
    assert!(renamed.contains("rename from old name"));
    assert!(renamed.contains("rename to -new name"));
    assert!(renamed.contains("+new") && !renamed.contains("-special"));

    let deleted = read(root, &second, Some("file[1].txt")).unwrap();
    assert!(deleted.contains("-special"));

    let empty = commit(root, Some(&second));
    assert!(read(root, &empty, None).unwrap().is_empty());
}

#[cfg(unix)]
#[test]
fn unsafe_or_ambiguous_names_cannot_widen_selection() {
    let tmp = repo();
    let root = tmp.path();

    fs::write(root.join("tab\tname"), "only one\n").unwrap();
    let initial = commit(root, None);
    let selected = read(root, &initial, Some("tab�name")).unwrap();
    assert!(selected.contains("+only one"));

    fs::write(root.join("tab\nname"), "duplicate\n").unwrap();
    fs::write(root.join("tab\tname"), "changed\n").unwrap();
    fs::write(root.join("abc\u{202e}def"), "hidden\n").unwrap();
    fs::write(root.join("abc�def"), "visible\n").unwrap();
    let ambiguous = commit(root, Some(&initial));

    for name in ["tab�name", "abc�def", "*"] {
        let result = read(root, &ambiguous, Some(name));
        assert_eq!(result, Err(Failure::AmbiguousPath));
    }
    assert_eq!(read(root, "--all", None), Err(Failure::Git));

    fs::remove_file(root.join("tab\tname")).unwrap();
    fs::create_dir(root.join("tab\tname")).unwrap();
    fs::write(root.join("tab\tname/unrelated"), "unrelated\n").unwrap();
    let replaced = commit(root, Some(&ambiguous));
    assert_eq!(
        read(root, &replaced, Some("tab�name")),
        Err(Failure::AmbiguousPath)
    );
}

#[test]
fn missing_object_and_shallow_boundary_are_distinct() {
    let tmp = repo();
    let root = tmp.path();

    fs::write(root.join("source"), "before\n").unwrap();
    let first = commit(root, None);
    fs::write(root.join("source"), "after\n").unwrap();
    let boundary = commit(root, Some(&first));
    fs::write(root.join(".git/shallow"), format!("{boundary}\n")).unwrap();

    assert_eq!(read(root, &boundary, None), Err(Failure::Shallow));
    assert!(read(root, &first, None).unwrap().contains("+before"));
    assert_eq!(read(root, &"1".repeat(40), None), Err(Failure::Missing));

    fs::write(root.join("source"), "latest\n").unwrap();
    let head = commit(root, Some(&boundary));
    assert!(read(root, &head, None).unwrap().contains("+latest"));

    let index = fs::read(root.join(".git/index")).unwrap();
    let blob = fixture(root, &["rev-parse", "HEAD:source"]);
    let object = root.join(".git/objects").join(&blob[..2]).join(&blob[2..]);
    fs::rename(&object, root.join("hidden")).unwrap();
    assert_eq!(read(root, &head, None), Err(Failure::Missing));

    fs::write(root.join("source"), "uncommitted work\n").unwrap();
    assert_eq!(read(root, &head, Some("source")), Err(Failure::Missing));

    fs::rename(root.join("hidden"), &object).unwrap();
    let patch = read(root, &head, Some("source")).unwrap();
    assert!(patch.contains("+latest") && !patch.contains("uncommitted"));
    assert_eq!(fs::read(root.join(".git/index")).unwrap(), index);
}

#[test]
fn utf8_filenames_crlf_and_patch_prefixes_are_stable() {
    let tmp = repo();
    let root = tmp.path();
    let name = "тест.rs";

    fs::write(root.join(name), "context\r\nbefore\r\n").unwrap();
    let first = commit(root, None);
    fs::write(root.join(name), "context\r\nafter\r\n").unwrap();
    let second = commit(root, Some(&first));

    for (key, value) in [
        ("core.quotePath", "true"),
        ("color.diff", "always"),
        ("diff.colorMoved", "default"),
        ("diff.noPrefix", "true"),
        ("diff.outputIndicatorNew", "X"),
        ("diff.outputIndicatorOld", "Y"),
        ("diff.outputIndicatorContext", "Z"),
    ] {
        fixture(root, &["config", "--local", key, value]);
    }

    let patch = read(root, &second, Some(name)).unwrap();
    assert!(patch.starts_with("diff --git a/тест.rs b/тест.rs"));
    assert!(patch.ends_with(" context\n-before\n+after"));
    assert!(!patch.contains(['\r', '�', '\x1b']));
}

#[test]
fn control_bytes_textconv_and_unbounded_lines() {
    let tmp = repo();
    let root = tmp.path();
    fs::write(root.join(".gitattributes"), "*.rs diff=noexec\n").unwrap();
    let body = format!("\x1b[2J\tcode\u{202e}\n{}\nafter\n", "𝄞".repeat(100_000));
    fs::write(root.join("file.rs"), body).unwrap();
    let oid = commit(root, None);

    fixture(
        root,
        &["config", "--local", "diff.noexec.textconv", "false"],
    );
    fixture(root, &["config", "--local", "diff.external", "false"]);

    let patch = read(root, &oid, Some("file.rs")).unwrap();
    assert!(patch.contains("+�[2J    code�"));
    assert!(patch.lines().all(|line| line.len() <= MAX_LINE_BYTES));
    assert!(patch.contains("[>8 KiB]\n+after"));
    assert!(!patch.contains(['\t', '\x1b', '\u{202e}']));
}
