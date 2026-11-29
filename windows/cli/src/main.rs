//! `limita-cli`: the console half of Limita for Windows.
//!
//! - `--capture-claude-status`: Claude Code's status-line command (see `statusline`).
//!   A GUI executable has no usable stdout on Windows, hence this separate console tool.
//! - `--dump`: reads every source once and prints what Limita would show.
//! - `--remove-hook`: restores Claude Code's own status line before a manual uninstall.

use std::io::{Read, Write};

use chrono::Utc;
use limita_core::statusline::{self, Configurator};
use limita_core::store::{Sources, Store};
use limita_core::{claude_cache::ClaudeStatusCache, codex_live::CodexLiveClient, locator, paths, view, Service};

fn main() {
    let arguments: Vec<String> = std::env::args().collect();
    let code = match arguments.get(1).map(String::as_str) {
        Some(statusline::FLAG) => capture(&arguments),
        Some("--dump") => dump(),
        Some("--remove-hook") => remove_hook(),
        _ => {
            eprintln!("usage: limita-cli --capture-claude-status | --dump | --remove-hook");
            2
        }
    };
    std::process::exit(code);
}

fn capture(arguments: &[String]) -> i32 {
    let mut input = Vec::new();
    let _ = std::io::stdin().read_to_end(&mut input);
    let mut stdout = std::io::stdout().lock();
    let code = statusline::run(
        arguments,
        &input,
        &ClaudeStatusCache::default_path(),
        &statusline::default_wrapped_file(),
        &mut stdout,
        Utc::now(),
    );
    let _ = stdout.flush();
    code
}

fn remove_hook() -> i32 {
    let Ok(executable) = std::env::current_exe() else { return 1 };
    match Configurator::new(executable).uninstall() {
        Ok(()) => 0,
        Err(error) => {
            eprintln!("Limita: {error}");
            1
        }
    }
}

/// Everything a first check on a new machine needs, without the app or its settings.
fn dump() -> i32 {
    println!("home:            {}", paths::home().display());
    println!("app data:        {}", paths::app_data().display());
    println!("claude CLI:      {}", describe(locator::find("claude")));
    println!("codex CLI:       {}", describe(locator::find("codex")));
    println!("codex to start:  {}", describe(CodexLiveClient::default().find_executable()));
    let credentials = paths::claude_dir().join(".credentials.json");
    println!("claude login:    {} ({})", credentials.display(), if credentials.is_file() { "found" } else { "missing" });
    #[cfg(windows)]
    println!("git bash:        {}", describe(statusline::git_bash()));
    if let Ok(executable) = std::env::current_exe() {
        let configurator = Configurator::new(executable);
        println!("status line:     {:?}", configurator.status());
        println!("stable location: {}", configurator.is_running_from_stable_location());
    }
    println!();

    // All services, and settings and seen resets in throwaway files so the app's are
    // untouched: a reset seen here must still be announced by the app. The DeepSeek
    // balance is read with the stored key, but its history stays in memory, so a dump
    // never adds a reading to the app's.
    let mut sources = Sources::standard(None);
    let temp = |name: &str| std::env::temp_dir().join(format!("limita-dump-{name}-{}.json", std::process::id()));
    sources.settings.file = temp("settings");
    sources.resets_file = temp("resets");
    sources.ledger_file = None;
    let files = [sources.settings.file.clone(), sources.resets_file.clone()];
    let store = Store::new(sources, || Service::ALL.into(), || {});
    if let Some(worker) = store.refresh(true) {
        let _ = worker.join();
    }
    for worker in store.refresh_resets() {
        let _ = worker.join();
    }
    for file in files {
        let _ = std::fs::remove_file(file);
    }

    let snapshot = store.snapshot();
    let now = Utc::now();
    println!("{}", view::tray(&snapshot, now).tooltip);
    println!();
    match serde_json::to_string_pretty(&view::panel(&snapshot, now)) {
        Ok(json) => println!("{json}"),
        Err(error) => eprintln!("{error}"),
    }
    0
}

fn describe(path: Option<std::path::PathBuf>) -> String {
    path.map_or("not found".into(), |p| p.display().to_string())
}
