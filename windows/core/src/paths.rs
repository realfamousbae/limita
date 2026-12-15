//! Where Limita keeps its own files. Shared by the app and `limita-cli`, so both agree
//! on the cache location whatever Tauri would derive from the bundle identifier.

use std::path::PathBuf;

/// The user's home folder (`%USERPROFILE%` on Windows).
pub fn home() -> PathBuf {
    if crate::providers::is_demo() {
        return demo_home(std::env::var_os("LIMITA_DEMO_HOME").map(PathBuf::from));
    }
    dirs::home_dir().unwrap_or_else(|| PathBuf::from("."))
}

/// Demo fixtures must not pick up a real Claude hook, Codex transcript or app setting.
fn demo_home(requested: Option<PathBuf>) -> PathBuf {
    requested.filter(|path| path.is_absolute())
        .filter(|path| !dirs::home_dir().is_some_and(|real| {
            std::fs::canonicalize(path).ok() == std::fs::canonicalize(real).ok()
        }))
        .unwrap_or_else(|| std::env::temp_dir().join(format!("limita-demo-{}", std::process::id())))
}

/// Keep overrides for local fake servers, without falling back to production in demo mode.
pub(crate) fn fixture_api(key: &str, default: &str) -> Option<String> {
    let url = std::env::var(key).ok().filter(|url| !url.is_empty());
    if !crate::providers::is_demo() {
        return url;
    }
    Some(url.filter(|url| is_loopback(url)).unwrap_or_else(|| default.to_owned()))
}

pub(crate) fn is_loopback(url: &str) -> bool {
    let Some(rest) = url.strip_prefix("http://").or_else(|| url.strip_prefix("https://")) else { return false };
    let host = rest.split('/').next().unwrap_or_default();
    let (name, port) = host.split_once(':').map_or((host, None), |(name, port)| (name, Some(port)));
    matches!(name, "127.0.0.1" | "localhost") && port.is_none_or(|port| port.parse::<u16>().is_ok())
}

/// `%APPDATA%\Limita` on Windows, `~/Library/Application Support/Limita` on macOS
/// (the same folder the macOS app uses, with the same file formats).
pub fn app_data() -> PathBuf {
    if crate::providers::is_demo() {
        return home().join("Limita Demo");
    }
    dirs::config_dir().unwrap_or_else(home).join("Limita")
}

pub fn claude_dir() -> PathBuf {
    home().join(".claude")
}

pub fn codex_dir() -> PathBuf {
    home().join(".codex")
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn demo_paths_never_default_to_user_files() {
        let fixture = tempfile::tempdir().unwrap();
        assert_eq!(demo_home(Some(fixture.path().into())), fixture.path());
        assert_ne!(demo_home(dirs::home_dir()), dirs::home_dir().unwrap());
        assert_eq!(demo_home(Some("relative".into())), demo_home(None));
        assert!(is_loopback("http://127.0.0.1:8377/ultra"));
        assert!(!is_loopback("https://127.0.0.1.example.org/"));
        assert!(!is_loopback("http://localhost:80@other/"));
    }
}
