//! `limita-cli`: the console half of Limita for Windows.
//!
//! - `--capture-claude-status`: Claude Code's status-line command (see `statusline`).
//!   A GUI executable has no usable stdout on Windows, hence this separate console tool.
//! - `--dump`: reports installation paths. Only a fixture profile queries providers.
//! - `--remove-hook`: restores Claude Code's own status line before a manual uninstall.

use std::io::{Read, Write};

use chrono::Utc;
use limita_core::statusline::{self, Configurator};
use limita_core::store::{Sources, Store};
use limita_core::{claude_cache::ClaudeStatusCache, codex_live::CodexLiveClient, locator, paths, view};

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
    if !limita_core::providers::is_demo() {
        println!("claude CLI:      {}", describe(locator::find("claude")));
        println!("codex CLI:       {}", describe(locator::find("codex")));
    }
    println!("codex to start:  {}", describe(CodexLiveClient::default().find_executable()));
    let credentials = paths::claude_dir().join(".credentials.json");
    println!("claude login:    {} ({})", credentials.display(), if credentials.is_file() { "found" } else { "missing" });
    #[cfg(windows)]
    println!("git bash:        {}", describe(statusline::git_bash()));
    let demo = limita_core::providers::is_demo();
    if let Ok(executable) = std::env::current_exe() {
        let configurator = Configurator::new(executable);
        if demo {
            println!("status line:     {}", status_label(configurator.status()));
        }
        println!("stable location: {}", configurator.is_running_from_stable_location());
    }
    println!();
    if !demo {
        // Do not construct production Sources. Even a refresh with an in-memory
        // ledger can read account secrets and spawn a signed-in Codex CLI.
        println!("Discovery only. Set LIMITA_FAKE_PROVIDERS=1 for a fixture dashboard.");
        println!();
        println!("{}", serde_json::json!({
            "mode": "discovery",
            "version": env!("CARGO_PKG_VERSION"),
            "arch": std::env::consts::ARCH,
            "services": []
        }));
        return 0;
    }

    // Keep settings, seen resets and spending in memory. A diagnostic read must
    // never rotate a provider session or change what the app would announce.
    let store = Store::diagnostic(Sources::standard(None));
    if let Some(worker) = store.refresh(true) {
        let _ = worker.join();
    }
    for worker in store.refresh_resets() {
        let _ = worker.join();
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

/// An existing command may contain API keys or personal shell arguments.
fn status_label(status: Result<statusline::Status, String>) -> &'static str {
    match status {
        Ok(statusline::Status::NotConfigured) => "not configured",
        Ok(statusline::Status::Foreign(_)) => "custom command",
        Ok(statusline::Status::Installed { wrapped: Some(_), .. }) => "Limita with a custom command",
        Ok(statusline::Status::Installed { .. }) => "Limita",
        Err(_) => "could not read settings",
    }
}

fn describe(path: Option<std::path::PathBuf>) -> String {
    path.map_or("not found".into(), |p| p.display().to_string())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn status_does_not_print_shell_commands() {
        let command = "custom-command private-value".to_owned();
        assert_eq!(status_label(Ok(statusline::Status::Foreign(command.clone()))), "custom command");
        let installed = statusline::Status::Installed { executable: "Limita".into(), wrapped: Some(command) };
        assert_eq!(status_label(Ok(installed)), "Limita with a custom command");
    }
}
