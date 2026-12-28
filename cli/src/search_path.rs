//! `limita path add|remove`, run by the Windows installer: puts this program's folder on
//! the user's PATH. The installer's own script language would cut a long PATH short.

#[cfg(windows)]
mod registry;

use std::process::ExitCode;

#[cfg(windows)]
pub fn run(add: bool) -> ExitCode {
    let folder = std::env::current_exe()
        .ok()
        .and_then(|program| Some(program.parent()?.to_str()?.to_owned()));
    let result = folder.ok_or(()).and_then(|folder| {
        registry::edit(|path| {
            if add {
                added(path, &folder)
            } else {
                removed(path, &folder)
            }
        })
    });
    ExitCode::from(u8::from(result.is_err()))
}

#[cfg(not(windows))]
pub fn run(_: bool) -> ExitCode {
    ExitCode::from(2)
}

/// The new PATH, or nothing if it stays the same. Other entries are never touched.
#[cfg(any(windows, test))]
fn added(path: &str, folder: &str) -> Option<String> {
    if path.split(';').any(|entry| same(entry, folder)) {
        return None;
    }
    // Windows' own PATH ends with a separator. It stays, so that removing restores it.
    Some(if path.is_empty() {
        folder.to_owned()
    } else if path.ends_with(';') {
        format!("{path}{folder};")
    } else {
        format!("{path};{folder}")
    })
}

#[cfg(any(windows, test))]
fn removed(path: &str, folder: &str) -> Option<String> {
    let kept: Vec<_> = path.split(';').filter(|e| !same(e, folder)).collect();
    let kept = kept.join(";");
    (kept != path).then_some(kept)
}

#[cfg(any(windows, test))]
fn same(entry: &str, folder: &str) -> bool {
    let bare = |text: &str| {
        let text = text.trim().trim_matches('"');
        text.trim_end_matches('\\').to_lowercase()
    };
    bare(entry) == bare(folder)
}

#[cfg(test)]
mod tests {
    use super::*;

    const FOLDER: &str = r"C:\Users\Аня\AppData\Local\Limita\cli";

    #[test]
    fn adds_once_and_removes_only_itself() {
        let other = r"%USERPROFILE%\bin;;C:\Tools\";
        let with = added(other, FOLDER).unwrap();
        assert_eq!(with, format!("{other};{FOLDER}"));
        assert_eq!(added(&with, FOLDER), None);
        assert_eq!(removed(&with, FOLDER).as_deref(), Some(other));
        assert_eq!(removed(other, FOLDER), None);

        assert_eq!(added("", FOLDER).as_deref(), Some(FOLDER));
        for before in ["", r"C:\a", r"C:\a;", r"C:\a;;", ";"] {
            let with = added(before, FOLDER).unwrap();
            assert_eq!(removed(&with, FOLDER).as_deref(), Some(before));
        }
        assert_eq!(removed(FOLDER, FOLDER).as_deref(), Some(""));
        assert_eq!(added(r#""c:\TOOLS\""#, r"C:\Tools"), None);
    }
}
