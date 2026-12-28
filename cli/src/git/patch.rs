//! A patch is a transient stream. It never becomes part of a snapshot.
use std::cell::Cell;
use std::ffi::OsString;
use std::io::{self, BufRead, BufReader};
use std::path::Path;
use std::process::{Child, ChildStdout, Command, Stdio};
use std::sync::mpsc::{self, Receiver, SyncSender};
use std::sync::{Arc, Mutex};
use std::thread::{self, JoinHandle};
use std::time::Duration;

use super::{git, valid_oid};

const QUEUED_UPDATES: usize = 4;
const MAX_BATCH_LINES: usize = 200;
const MAX_BATCH_BYTES: usize = 256 * 1024;
const MAX_LINE_BYTES: usize = 8 * 1024;
const MAX_PATH_BYTES: usize = 64 * 1024;
const TRUNCATED: &str = " … [>8 KiB]";
const CONSENT_POLL: Duration = Duration::from_millis(100);
const EXIT_POLL: Duration = Duration::from_millis(1);

#[derive(Debug)]
pub enum Update {
    Lines(Vec<String>),
    Paused,
    Done,
    Failed(Failure),
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Failure {
    Git,
    Missing,
    Shallow,
    AmbiguousPath,
}

pub struct Stream {
    updates: Option<Receiver<Update>>,
    resume: Option<SyncSender<()>>,
    phase: Cell<Phase>,
    process: Arc<Process>,
    worker: Option<JoinHandle<()>>,
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum Phase {
    Reading,
    Paused,
    Finished,
}

impl Stream {
    pub fn start(
        root: &Path,
        oid: &str,
        file: Option<&str>,
        limit: usize,
    ) -> Result<Self, Failure> {
        if !valid_oid(oid) {
            return Err(Failure::Git);
        }
        if file.is_some_and(str::is_empty) {
            return Err(Failure::AmbiguousPath);
        }

        let (send, updates) = mpsc::sync_channel(QUEUED_UPDATES);
        let (resume, wait) = mpsc::sync_channel(1);
        let process = Arc::new(Process::default());
        let worker_process = Arc::clone(&process);

        let root = root.to_path_buf();
        let oid = oid.to_owned();
        let file = file.map(str::to_owned);
        let worker = thread::Builder::new()
            .spawn(move || {
                let read = |stdout: &mut dyn BufRead| {
                    stream_lines(stdout, limit, &send, wait, &worker_process)
                };
                let result = worker_process.patch(&root, &oid, file.as_deref(), read);
                let final_update = match result {
                    Ok(()) => Update::Done,
                    Err(reason) => Update::Failed(reason),
                };
                let _ = send.send(final_update);
            })
            .map_err(|_| Failure::Git)?;

        Ok(Self {
            updates: Some(updates),
            resume: Some(resume),
            phase: Cell::new(Phase::Reading),
            process,
            worker: Some(worker),
        })
    }

    pub fn poll(&self) -> Option<Update> {
        if self.phase.get() == Phase::Finished {
            return None;
        }
        let updates = self.updates.as_ref()?;
        let update = match updates.try_recv() {
            Ok(update) => update,
            Err(mpsc::TryRecvError::Empty) => {
                return None;
            }
            Err(mpsc::TryRecvError::Disconnected) => Update::Failed(Failure::Git),
        };

        let phase = match update {
            Update::Paused => Phase::Paused,
            Update::Done | Update::Failed(_) => Phase::Finished,
            Update::Lines(_) => Phase::Reading,
        };
        self.phase.set(phase);
        Some(update)
    }

    pub fn resume(&self) {
        if self.phase.get() != Phase::Paused {
            return;
        }
        if let Some(resume) = &self.resume {
            self.phase.set(Phase::Reading);
            let _ = resume.try_send(());
        }
    }
}

impl Drop for Stream {
    fn drop(&mut self) {
        // Wake a blocked writer, a worker waiting for consent, or a reader
        // stalled inside Git. Joining before any of these can deadlock.
        self.updates.take();
        self.resume.take();
        self.process.stop();

        if let Some(worker) = self.worker.take() {
            let _ = worker.join();
        }
    }
}

#[derive(Default)]
struct Running {
    stopped: bool,
    child: Option<Child>,
}

#[derive(Default)]
struct Process(Mutex<Running>);

impl Process {
    fn wait_for_consent(&self, resume: &Receiver<()>) -> Result<(), Failure> {
        // A small remainder can fit entirely in the pipe. Reap Git even if
        // the user never asks to see that remainder. Child caches the status.
        loop {
            match resume.recv_timeout(CONSENT_POLL) {
                Ok(()) => {
                    return Ok(());
                }
                Err(mpsc::RecvTimeoutError::Disconnected) => {
                    return Err(Failure::Git);
                }
                Err(mpsc::RecvTimeoutError::Timeout) => {}
            }

            let finished = {
                let mut state = self.0.lock().map_err(|_| Failure::Git)?;
                let child = state.child.as_mut().ok_or(Failure::Git)?;
                child.try_wait().map_err(|_| Failure::Git)?.is_some()
            };
            if finished {
                return resume.recv().map_err(|_| Failure::Git);
            }
        }
    }

    fn stop(&self) {
        let child = {
            let mut state = self.0.lock().unwrap_or_else(|error| error.into_inner());
            state.stopped = true;
            state.child.take()
        };

        if let Some(mut child) = child {
            let _ = child.kill();
            let _ = child.wait();
        }
    }

    fn run<T>(
        &self,
        cmd: &mut Command,
        read: impl FnOnce(&mut dyn BufRead) -> Result<T, Failure>,
    ) -> Result<T, Failure> {
        let stdout = self.start_child(cmd)?;
        let result = read(&mut BufReader::new(stdout));
        if result.is_err() {
            self.stop();
            return result;
        }

        self.wait_for_exit()?;
        result
    }

    fn start_child(&self, command: &mut Command) -> Result<ChildStdout, Failure> {
        let mut state = self.0.lock().map_err(|_| Failure::Git)?;
        if state.stopped {
            return Err(Failure::Git);
        }

        command.stdout(Stdio::piped());
        let mut child = command.spawn().map_err(|_| Failure::Git)?;
        let stdout = child.stdout.take().ok_or(Failure::Git)?;
        state.child = Some(child);
        Ok(stdout)
    }

    fn wait_for_exit(&self) -> Result<(), Failure> {
        // Never hold the cancellation lock while waiting for Git to finish.
        let status = loop {
            let mut state = self.0.lock().map_err(|_| Failure::Git)?;
            let child = state.child.as_mut().ok_or(Failure::Git)?;

            match child.try_wait() {
                Ok(Some(status)) => {
                    state.child = None;
                    break status;
                }
                Ok(None) => {
                    drop(state);
                    thread::sleep(EXIT_POLL);
                }
                Err(_) => {
                    drop(state);
                    self.stop();
                    return Err(Failure::Git);
                }
            }
        };

        match status.code() {
            Some(0) => Ok(()),
            Some(128) => Err(Failure::Missing),
            _ => Err(Failure::Git),
        }
    }

    fn patch(
        &self,
        root: &Path,
        oid: &str,
        file: Option<&str>,
        read: impl FnOnce(&mut dyn BufRead) -> Result<(), Failure>,
    ) -> Result<(), Failure> {
        self.check_boundary(root, oid)?;
        let paths = match file {
            Some(file) => self.file_paths(root, oid, file)?,
            None => Vec::new(),
        };

        let mut command = diff(root);
        command.args([
            "--patch",
            "--unified=3",
            "--src-prefix=a/",
            "--dst-prefix=b/",
            "--output-indicator-new=+",
            "--output-indicator-old=-",
            "--output-indicator-context= ",
            oid,
            "--",
        ]);
        self.run(command.args(&paths), read)
    }

    fn check_boundary(&self, root: &Path, oid: &str) -> Result<(), Failure> {
        let mut query = git(root);
        query.args(["rev-parse", "--is-shallow-repository"]);
        let shallow = self
            .run(&mut query, |reader| {
                let answer = field(reader, b'\n')?;
                Ok(answer.is_some_and(|line| line.trim_ascii() == b"true"))
            })
            .map_err(|_| Failure::Git)?;
        if !shallow {
            return Ok(());
        }

        let mut parents = git(root);
        parents.args(["rev-list", "--parents", "--no-walk", oid, "--"]);
        let root_commit = self.run(&mut parents, |reader| {
            let ids = field(reader, b'\n')?;
            Ok(ids.is_some_and(|line| !line.contains(&b' ')))
        })?;
        if !root_commit {
            return Ok(());
        }

        // A real initial commit has no parent header. At a shallow boundary
        // the commit still contains that header, but rev-list hides it.
        self.run(git(root).args(["cat-file", "commit", oid]), |reader| {
            let _tree = field(reader, b'\n')?;
            let parent = field(reader, b'\n')?;
            if parent.is_some_and(|line| line.starts_with(b"parent ")) {
                return Err(Failure::Shallow);
            }

            io::copy(reader, &mut io::sink()).map_err(|_| Failure::Git)?;
            Ok(())
        })
    }

    fn file_paths(&self, root: &Path, oid: &str, file: &str) -> Result<Vec<OsString>, Failure> {
        // Only pass raw paths obtained from this commit back to Git. Even a
        // literal pathspec can match a subtree if a file became a directory.
        let paths = self.resolve(root, oid, file, &[])?;
        let verified = self.resolve(root, oid, file, &paths)?;
        if verified != paths {
            return Err(Failure::AmbiguousPath);
        }

        Ok(paths)
    }

    fn resolve(
        &self,
        root: &Path,
        oid: &str,
        file: &str,
        paths: &[OsString],
    ) -> Result<Vec<OsString>, Failure> {
        let mut command = diff(root);
        command.args(["--name-status", "-z", oid, "--"]).args(paths);

        let restricted = !paths.is_empty();
        let found = self.run(&mut command, |reader| {
            matching_paths(reader, file, restricted)
        })?;
        found.ok_or(Failure::AmbiguousPath)
    }
}

// Returning None lets the caller check Git's exit status before reporting
// an unmatched path. A missing object can produce an empty stream too.
fn matching_paths(
    reader: &mut dyn BufRead,
    file: &str,
    restricted: bool,
) -> Result<Option<Vec<OsString>>, Failure> {
    let mut found = None;
    while let Some(status) = field(reader, 0)? {
        let first = field(reader, 0)?.ok_or(Failure::Git)?;
        let mut names = vec![first];
        if matches!(status.first(), Some(b'R' | b'C')) {
            names.push(field(reader, 0)?.ok_or(Failure::Git)?);
        }

        let matches = names.iter().any(|name| same_display_path(name, file));
        if !matches && !restricted {
            continue;
        }
        if !matches || found.is_some() {
            return Err(Failure::AmbiguousPath);
        }

        let paths = names.into_iter().map(raw_path).collect::<Result<_, _>>()?;
        found = Some(paths);
    }
    Ok(found)
}

fn diff(root: &Path) -> Command {
    let mut command = git(root);
    // Keep tree-to-tree comparisons independent of the current index. Git
    // can otherwise substitute a worktree file for a missing object.
    command
        .env("GIT_INDEX_FILE", "")
        .env("GIT_LITERAL_PATHSPECS", "1");
    command.args([
        "-c",
        "core.quotePath=false",
        "diff-tree",
        "-r",
        "--root",
        "--no-commit-id",
        "--no-color",
        "--no-color-moved",
        "--no-color-moved-ws",
        "--no-ext-diff",
        "--no-textconv",
        "--no-relative",
        "--find-renames=50%",
        "--submodule=short",
    ]);

    command
}

fn raw_path(bytes: Vec<u8>) -> Result<OsString, Failure> {
    if bytes.is_empty() {
        return Err(Failure::AmbiguousPath);
    }

    #[cfg(unix)]
    {
        use std::os::unix::ffi::OsStringExt;
        Ok(OsString::from_vec(bytes))
    }
    #[cfg(not(unix))]
    String::from_utf8(bytes)
        .map(OsString::from)
        .map_err(|_| Failure::AmbiguousPath)
}

fn printable(c: char) -> char {
    let directional = matches!(c, '\u{061c}' | '\u{200e}' | '\u{200f}')
        || matches!(c, '\u{2028}'..='\u{202e}' | '\u{2066}'..='\u{2069}');
    if c.is_control() || directional {
        return '�';
    }
    c
}

fn same_display_path(raw: &[u8], file: &str) -> bool {
    // Both numstat and the UI sanitize names. In particular a bidi override
    // and a literal replacement character can be visually indistinguishable.
    String::from_utf8_lossy(raw)
        .chars()
        .map(printable)
        .eq(file.chars().map(printable))
}

fn field(reader: &mut dyn BufRead, delimiter: u8) -> Result<Option<Vec<u8>>, Failure> {
    let mut value = Vec::new();
    match record(reader, delimiter, &mut value, MAX_PATH_BYTES)? {
        None => Ok(None),
        Some(false) => Ok(Some(value)),
        Some(true) => Err(Failure::AmbiguousPath),
    }
}

// Unlike read_until, a single minified line cannot grow the buffer without
// bound. Consume its entire tail to preserve the line count and hunk syntax.
fn record(
    reader: &mut dyn BufRead,
    delimiter: u8,
    out: &mut Vec<u8>,
    limit: usize,
) -> Result<Option<bool>, Failure> {
    out.clear();
    let mut truncated = false;
    loop {
        let bytes = reader.fill_buf().map_err(|_| Failure::Git)?;
        if bytes.is_empty() {
            let has_record = !out.is_empty() || truncated;
            return Ok(has_record.then_some(truncated));
        }

        let stop = bytes.iter().position(|&byte| byte == delimiter);
        let available = stop.unwrap_or(bytes.len());
        let take = available.min(limit - out.len());
        out.extend_from_slice(&bytes[..take]);
        truncated |= take < available;

        reader.consume(available + usize::from(stop.is_some()));
        if stop.is_some() {
            return Ok(Some(truncated));
        }
    }
}

fn render_line(bytes: &[u8], mut truncated: bool) -> String {
    const TAB: &str = "    ";
    let bytes = bytes.strip_suffix(b"\r").unwrap_or(bytes);
    let mut line = String::with_capacity(bytes.len());
    for character in String::from_utf8_lossy(bytes).chars() {
        let mut encoded = [0; 4];
        let glyph: &str = if character == '\t' {
            TAB
        } else {
            printable(character).encode_utf8(&mut encoded)
        };
        if line.len() + glyph.len() > MAX_LINE_BYTES {
            truncated = true;
            break;
        }
        line.push_str(glyph);
    }

    if truncated {
        let boundary = line.floor_char_boundary(MAX_LINE_BYTES - TRUNCATED.len());
        line.truncate(boundary);
        line.push_str(TRUNCATED);
    }
    line
}

fn stream_lines(
    reader: &mut dyn BufRead,
    limit: usize,
    tx: &SyncSender<Update>,
    resume: Receiver<()>,
    process: &Process,
) -> Result<(), Failure> {
    let send = |update| tx.send(update).map_err(|_| Failure::Git);
    let mut batch = Vec::with_capacity(MAX_BATCH_LINES);
    let mut batch_bytes = 0;
    let mut raw = Vec::new();
    let mut preview_left = Some(limit);

    loop {
        if preview_left == Some(0) {
            // Peek without consuming the first byte of the next line.
            if reader.fill_buf().map_err(|_| Failure::Git)?.is_empty() {
                break;
            }
            send(Update::Paused)?;
            process.wait_for_consent(&resume)?;
            preview_left = None;
        }

        let Some(truncated) = record(reader, b'\n', &mut raw, MAX_LINE_BYTES)? else {
            break;
        };
        let rendered = render_line(&raw, truncated);
        batch_bytes += rendered.len();
        batch.push(rendered);
        if let Some(remaining) = &mut preview_left {
            *remaining -= 1;
        }

        let full = batch.len() >= MAX_BATCH_LINES || batch_bytes >= MAX_BATCH_BYTES;
        if full || preview_left == Some(0) {
            send(Update::Lines(batch))?;
            batch = Vec::with_capacity(MAX_BATCH_LINES);
            batch_bytes = 0;
        }
    }

    if !batch.is_empty() {
        send(Update::Lines(batch))?;
    }
    Ok(())
}

#[cfg(test)]
mod tests;
