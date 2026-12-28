use super::*;
use crate::model::{Palette, Repo, Theme};
use std::fs::File;
#[cfg(unix)]
use std::os::unix::fs::{PermissionsExt, symlink};

fn fixture_key(_: bool) -> Result<Key, ()> {
    Ok(Key::new(vec![45; KEY_BYTES]))
}

fn snapshot(path: &str) -> Snapshot {
    Snapshot {
        repo: Repo {
            common: path.into(),
            ..Repo::default()
        },
        ..Snapshot::default()
    }
}

#[test]
fn protected_on_disk_and_cannot_reopen_with_wrong_key() {
    let tmp = tempfile::tempdir().unwrap();
    let root = tmp.path().join("vault");
    let path = root.join(DATABASE);
    let mut vault = Vault::open_at(&root, fixture_key).unwrap();

    let settings = Settings {
        roots: vec!["private-root".into()],
        ..Settings::default()
    };
    vault.save_settings(&settings).unwrap();
    vault.save(&snapshot("private-repo")).unwrap();

    assert!(Vault::open_at(&root, fixture_key).is_err());
    #[cfg(unix)]
    {
        let mode = |path: &Path| path.metadata().unwrap().permissions().mode() & 0o777;
        assert_eq!(mode(&root), 0o700);
        assert_eq!(mode(&path), 0o600);
    }

    const SQLITE_TEMP_MEMORY: u8 = 2;
    let temporary_storage: u8 = vault
        .db
        .query_row("PRAGMA temp_store", [], |row| row.get(0))
        .unwrap();
    assert_eq!(temporary_storage, SQLITE_TEMP_MEMORY);
    drop(vault);

    let bytes = fs::read(&path).unwrap();
    assert!(!bytes.starts_with(b"SQLite format"));
    assert!(!bytes.windows(8).any(|piece| piece == b"private-"));

    let wrong_key = |_| Ok(Key::new(vec![22; KEY_BYTES]));
    assert!(Vault::open_at(&root, wrong_key).is_err());

    let vault = Vault::open_at(&root, fixture_key).unwrap();
    let restored = vault.settings().unwrap().unwrap();
    assert_eq!(restored.roots, settings.roots);
    let repositories = vault.load().unwrap();
    assert_eq!(repositories[0].repo.common, Path::new("private-repo"));
}

#[test]
fn deletes_only_the_requested_data() {
    let tmp = tempfile::tempdir().unwrap();
    let root = tmp.path().join("vault");
    let mut vault = Vault::open_at(&root, fixture_key).unwrap();

    assert!(vault.settings().unwrap().is_none());
    vault.save_settings(&Settings::default()).unwrap();

    vault.save(&snapshot("a")).unwrap();
    vault.save(&snapshot("b")).unwrap();
    vault.save(&snapshot("a")).unwrap();
    assert_eq!(vault.load().unwrap().len(), 2);

    vault.retain(&["b".into()]).unwrap();
    let remaining = vault.load().unwrap();
    assert_eq!(remaining.len(), 1);
    assert_eq!(remaining[0].repo.common, Path::new("b"));

    vault.clear().unwrap();
    assert!(vault.load().unwrap().is_empty());
    assert!(vault.settings().unwrap().is_some());

    let unrelated = root.join("unrelated");
    File::create(&unrelated).unwrap();

    let mut key_deleted = false;
    vault
        .erase_with(|| {
            key_deleted = true;
            Ok(())
        })
        .unwrap();

    assert!(key_deleted);
    assert!(!root.join(DATABASE).exists());
    assert!(unrelated.exists());
}

#[test]
fn fails_closed_without_key_or_with_multiple_links() {
    let tmp = tempfile::tempdir().unwrap();
    let root = tmp.path().join("vault");
    assert!(Vault::open_at(&root, |_| Err(())).is_err());
    assert!(!root.join(DATABASE).exists());

    let other = root.join("other");
    File::create(&other).unwrap();
    fs::hard_link(&other, root.join(DATABASE)).unwrap();
    assert!(Vault::open_at(&root, fixture_key).is_err());
    assert_eq!(other.metadata().unwrap().len(), 0);
}

#[cfg(unix)]
#[test]
fn rejects_symlinks() {
    let tmp = tempfile::tempdir().unwrap();
    let root = tmp.path().join("vault");
    assert!(Vault::open_at(&root, |_| Err(())).is_err());

    let alias = tmp.path().join("alias");
    symlink(&root, &alias).unwrap();
    assert!(Vault::open_at(&alias, fixture_key).is_err());

    let other = tmp.path().join("other");
    symlink(&other, root.join(DATABASE)).unwrap();
    assert!(Vault::open_at(&root, fixture_key).is_err());
    assert!(!other.exists());
}

fn write_reopen_and_erase(root: &Path, account: &str) -> Result<(), ()> {
    let load = |new| secret(account, new);
    let mut first = Vault::open_at(root, load)?;
    first.save(&snapshot("sample"))?;
    drop(first);

    let reopened = Vault::open_at(root, load)?;
    let loaded = reopened.load()?;
    reopened.erase_with(|| keychain::delete(SERVICE, account))?;

    if loaded.len() != 1 || loaded[0].repo.common != Path::new("sample") {
        return Err(());
    }
    Ok(())
}

#[test]
#[ignore = "Creates and removes a disposable OS credential and encrypted database"]
fn disposable_keychain_roundtrip() {
    let account = format!("selftest-{:016x}", getrandom::u64().unwrap());
    let tmp = tempfile::tempdir().unwrap();
    let root = tmp.path().join("vault");

    assert!(keychain::read(SERVICE, &account).unwrap().is_none());
    assert!(secret(&account, false).is_err());

    let result = write_reopen_and_erase(&root, &account);
    if result.is_err() {
        let _ = keychain::delete(SERVICE, &account);
    }

    assert!(result.is_ok());
    assert!(keychain::read(SERVICE, &account).unwrap().is_none());
    assert!(!root.join(DATABASE).exists());
}

#[test]
fn existing_settings_gain_defaults_and_new_preferences_round_trip() {
    let temp = tempfile::tempdir().unwrap();
    let root = temp.path().join("vault");
    let key = |_| Ok(Key::new(vec![19; KEY_BYTES]));
    let mut vault = Vault::open_at(&root, key).unwrap();

    let original = br#"{
        "roots":["/demo"], "excluded":[], "profiles":[], "english":true,
        "all_files":true, "reduced_motion":false, "theme":"Light"
    }"#;

    vault
        .db
        .execute(
            "INSERT INTO settings (id,data) VALUES(1,?1)",
            [original.as_slice()],
        )
        .unwrap();

    let mut prefs = vault.settings().unwrap().unwrap();
    assert_eq!(prefs.palette, Palette::Ocean);
    assert_eq!(prefs.theme, Theme::Light);
    assert_eq!(prefs.diff_limit(), 5_000);

    prefs.palette = Palette::Amber;
    prefs.diff_line_limit = std::num::NonZeroUsize::new(7_000);
    vault.save_settings(&prefs).unwrap();
    drop(vault);

    let vault = Vault::open_at(&root, key).unwrap();
    let restored = vault.settings().unwrap().unwrap();
    assert_eq!(restored.palette, Palette::Amber);
    assert_eq!(restored.theme, Theme::Light);
    assert_eq!(restored.diff_limit(), 7_000);
    assert_eq!(restored.roots, prefs.roots);
    assert!(restored.all_files && restored.english);
}

#[test]
fn a_session_waits_for_a_short_export() {
    let tmp = tempfile::tempdir().unwrap();
    let root = tmp.path().join("vault");
    let export = Vault::open_at(&root, fixture_key).unwrap();

    let reader = std::thread::spawn(move || {
        std::thread::sleep(BRIEF_WAIT * 4);
        drop(export);
    });
    assert!(Vault::open_within(&root, SESSION_WAIT, fixture_key).is_ok());
    reader.join().unwrap();
}

fn old_vault(root: &Path) -> Vault {
    let mut old = Vault::open_at(root, fixture_key).unwrap();
    let settings = Settings {
        roots: vec!["old-root".into()],
        ..Settings::default()
    };
    old.save_settings(&settings).unwrap();
    old.save(&snapshot("old-repo")).unwrap();
    old
}

fn new_key(_: bool) -> Result<Key, ()> {
    Ok(Key::new(vec![46; KEY_BYTES]))
}

#[test]
fn moves_the_old_settings_once_and_keeps_the_original() {
    let tmp = tempfile::tempdir().unwrap();
    let (old, new) = (tmp.path().join("old"), tmp.path().join("new"));
    drop(old_vault(&old));

    let mut vault = Vault::open_at(&new, new_key).unwrap();
    vault.adopt(&old, BRIEF_WAIT, fixture_key).unwrap();
    drop(vault);

    let mut vault = Vault::open_at(&new, new_key).unwrap();
    let mut settings = vault.settings().unwrap().unwrap();
    assert_eq!(settings.roots, [PathBuf::from("old-root")]);
    assert_eq!(vault.load().unwrap().len(), 1);

    settings.roots = vec!["changed".into()];
    vault.save_settings(&settings).unwrap();
    vault.adopt(&old, BRIEF_WAIT, |_| panic!()).unwrap();
    let kept = vault.settings().unwrap().unwrap();
    assert_eq!(kept.roots, [PathBuf::from("changed")]);

    let original = Vault::open_at(&old, fixture_key).unwrap();
    assert!(original.settings().unwrap().is_some());
    assert_eq!(original.load().unwrap().len(), 1);
}

#[test]
fn an_open_or_interrupted_old_vault_is_moved_on_a_later_start() {
    let tmp = tempfile::tempdir().unwrap();
    let (old, new) = (tmp.path().join("old"), tmp.path().join("new"));
    let running = old_vault(&old);

    let mut vault = Vault::open_at(&new, new_key).unwrap();
    assert!(vault.adopt(&old, BRIEF_WAIT, fixture_key).is_err());
    assert!(vault.settings().unwrap().is_none());
    drop(running);

    // A failure half way must leave nothing behind that looks like a finished move.
    let trigger = "CREATE TRIGGER stop BEFORE INSERT ON settings
                   BEGIN SELECT RAISE(ABORT, 'stop'); END";
    vault.db.execute_batch(trigger).unwrap();
    assert!(vault.adopt(&old, BRIEF_WAIT, fixture_key).is_err());
    assert!(vault.settings().unwrap().is_none());
    assert!(vault.load().unwrap().is_empty());

    vault.db.execute_batch("DROP TRIGGER stop").unwrap();
    vault.adopt(&old, BRIEF_WAIT, fixture_key).unwrap();
    assert!(vault.settings().unwrap().is_some());
}

#[test]
fn an_unreadable_old_vault_does_not_block_a_new_start() {
    let tmp = tempfile::tempdir().unwrap();
    let (old, new) = (tmp.path().join("old"), tmp.path().join("new"));
    drop(old_vault(&old));

    let mut vault = Vault::open_at(&new, new_key).unwrap();
    vault.adopt(&old, BRIEF_WAIT, |_| Err(())).unwrap();
    vault.adopt(&old, BRIEF_WAIT, new_key).unwrap();
    assert!(vault.settings().unwrap().is_none());

    let missing = tmp.path().join("missing");
    vault.adopt(&missing, BRIEF_WAIT, fixture_key).unwrap();
    assert!(!missing.exists());
}
