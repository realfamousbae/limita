//! Private, disposable Git index. Never retry a failed encrypted open as plain SQLite.

use std::collections::HashSet;
use std::fs;
use std::io::ErrorKind;
use std::path::{Path, PathBuf};
use std::time::Duration;

use rusqlite::{Connection, MAIN_DB, OpenFlags, OptionalExtension, params};
use zeroize::Zeroizing;

use crate::model::{Settings, Snapshot};

const DATABASE: &str = "recap.db";
const SIDECARS: [&str; 3] = ["-wal", "-shm", "-journal"];
const ACCOUNT: &str = "vault-v1";
const KEY_BYTES: usize = 32;

// `export` holds the lock while it reads. A terminal session waits for it instead of
// starting with empty settings; the export itself gives up soon if a session is open.
const SESSION_WAIT: Duration = Duration::from_secs(3);
const BRIEF_WAIT: Duration = Duration::from_millis(100);
const LOCK_RETRY: Duration = Duration::from_millis(5);

type Key = Zeroizing<Vec<u8>>;

#[cfg(unix)]
mod unix;
#[cfg(unix)]
use unix::Lock;
#[cfg(windows)]
mod windows;
#[cfg(windows)]
use windows::{Lock, keychain};

#[cfg(target_os = "linux")]
mod keychain {
    use super::Key;
    use keyring::{Entry, Error};

    fn entry(account: &str) -> Result<Entry, ()> {
        Entry::new("lcommit-recap", account).map_err(|_| ())
    }

    pub fn read(account: &str) -> Result<Option<Key>, ()> {
        match entry(account)?.get_secret() {
            Ok(secret) => Ok(Some(Key::new(secret))),
            Err(Error::NoEntry) => Ok(None),
            Err(_) => Err(()),
        }
    }

    pub fn write(account: &str, key: &[u8]) -> Result<(), ()> {
        entry(account)?.set_secret(key).map_err(|_| ())
    }

    pub fn delete(account: &str) -> Result<(), ()> {
        entry(account)?.delete_credential().map_err(|_| ())
    }
}

#[cfg(target_os = "macos")]
mod keychain {
    use security_framework::passwords::{
        PasswordOptions, delete_generic_password_options, generic_password,
        set_generic_password_options,
    };

    use super::Key;

    const ITEM_NOT_FOUND: i32 = -25300;

    fn options(account: &str) -> PasswordOptions {
        let mut options = PasswordOptions::new_generic_password("lcommit-recap", account);
        options.set_access_synchronized(Some(false));
        options
    }

    pub fn read(account: &str) -> Result<Option<Key>, ()> {
        match generic_password(options(account)) {
            Ok(secret) => Ok(Some(Key::new(secret))),
            Err(error) if error.code() == ITEM_NOT_FOUND => Ok(None),
            Err(_) => Err(()),
        }
    }

    pub fn write(account: &str, key: &[u8]) -> Result<(), ()> {
        set_generic_password_options(key, options(account)).map_err(|_| ())
    }

    pub fn delete(account: &str) -> Result<(), ()> {
        delete_generic_password_options(options(account)).map_err(|_| ())
    }
}

fn secret(account: &str, new_database: bool) -> Result<Key, ()> {
    // Missing credentials for an existing vault must never trigger rotation.
    // A locked or unavailable service returns an error, not a missing entry.
    if let Some(key) = keychain::read(account)? {
        return Ok(key);
    }
    if !new_database {
        return Err(());
    }

    let mut key = Key::new(vec![0; KEY_BYTES]);
    getrandom::fill(&mut key).map_err(|_| ())?;
    keychain::write(account, &key)?;
    Ok(key)
}

fn default_root() -> Result<PathBuf, ()> {
    Ok(dirs::data_local_dir().ok_or(())?.join("lcommit-recap"))
}

pub struct Vault {
    db: Connection,
    // Serialize first-run key creation and prevent a second process from
    // resurrecting cleared data when the user requests a full reset.
    lock: Lock,
}

impl Vault {
    pub fn open() -> Result<Self, ()> {
        let load_key = |is_new| secret(ACCOUNT, is_new);
        Self::open_within(&default_root()?, SESSION_WAIT, load_key)
    }

    /// Never creates the folder, the database or its key.
    pub fn open_existing() -> Result<Option<Self>, ()> {
        Self::open_existing_at(&default_root()?, |is_new| secret(ACCOUNT, is_new))
    }

    pub(crate) fn open_existing_at(
        root: &Path,
        load_key: impl FnOnce(bool) -> Result<Key, ()>,
    ) -> Result<Option<Self>, ()> {
        match root.join(DATABASE).symlink_metadata() {
            Ok(_) => (),
            Err(error) if error.kind() == ErrorKind::NotFound => {
                return Ok(None);
            }
            Err(_) => {
                return Err(());
            }
        }

        // The file can vanish before the lock is ours. Don't make a new one then.
        let existing_key = |is_new| if is_new { Err(()) } else { load_key(false) };
        Self::open_within(root, BRIEF_WAIT, existing_key).map(Some)
    }

    #[cfg(test)]
    pub(crate) fn open_at(
        root: &Path,
        load_key: impl FnOnce(bool) -> Result<Key, ()>,
    ) -> Result<Self, ()> {
        Self::open_within(root, BRIEF_WAIT, load_key)
    }

    fn open_within(
        root: &Path,
        wait: Duration,
        load_key: impl FnOnce(bool) -> Result<Key, ()>,
    ) -> Result<Self, ()> {
        let lock = Lock::acquire(root, wait)?;
        let path = lock.root.join(DATABASE);
        let is_new = !lock.exists(&path)?;
        for suffix in SIDECARS {
            // Validate sidecar permissions even when the main database exists.
            let companion = lock.root.join(format!("{DATABASE}{suffix}"));
            let exists = lock.exists(&companion)?;
            if exists && is_new {
                return Err(());
            }
        }

        let key = load_key(is_new)?;
        if key.len() != KEY_BYTES {
            return Err(());
        }

        if is_new {
            lock.create(&path)?;
        }
        let db = Self::connect(&path, key)?;

        Ok(Self { db, lock })
    }

    fn connect(path: &Path, key: Key) -> Result<Connection, ()> {
        let flags = OpenFlags::SQLITE_OPEN_READ_WRITE | OpenFlags::SQLITE_OPEN_NOFOLLOW;
        let db = Connection::open_with_flags(path, flags).map_err(|_| ())?;

        // Supply the binary key before the first read, without embedding it in SQL.
        let rekey = false;
        db.key(Some(MAIN_DB), key.as_slice(), rekey)
            .map_err(|_| ())?;
        drop(key);

        db.execute_batch(
            "PRAGMA cipher_log_level = NONE;
             PRAGMA temp_store = MEMORY;
             PRAGMA trusted_schema = OFF;
             PRAGMA secure_delete = ON;
             PRAGMA auto_vacuum = FULL;
             PRAGMA journal_mode = DELETE;
             CREATE TABLE IF NOT EXISTS settings (
                 id INTEGER PRIMARY KEY CHECK(id = 1), data BLOB NOT NULL
             );
             CREATE TABLE IF NOT EXISTS snapshots (
                 repository BLOB PRIMARY KEY NOT NULL, data BLOB NOT NULL
             );",
        )
        .map_err(|_| ())?;

        Ok(db)
    }

    pub fn settings(&self) -> Result<Option<Settings>, ()> {
        let sql = "SELECT data FROM settings WHERE id=1";
        let result = self
            .db
            .query_row(sql, [], |row| row.get::<_, Vec<u8>>(0).map(Zeroizing::new));
        let Some(bytes) = result.optional().map_err(|_| ())? else {
            return Ok(None);
        };

        let settings = serde_json::from_slice(&bytes).map_err(|_| ())?;
        Ok(Some(settings))
    }

    pub fn save_settings(&mut self, settings: &Settings) -> Result<(), ()> {
        let sql = "INSERT OR REPLACE INTO settings VALUES (1, ?1)";
        let data = Zeroizing::new(serde_json::to_vec(settings).map_err(|_| ())?);

        self.db.execute(sql, [data.as_slice()]).map_err(|_| ())?;
        Ok(())
    }

    pub fn load(&self) -> Result<Vec<Snapshot>, ()> {
        let sql = "SELECT data FROM snapshots ORDER BY repository";
        let mut query = self.db.prepare(sql).map_err(|_| ())?;
        let mut rows = query.query([]).map_err(|_| ())?;

        let mut snapshots = Vec::new();
        while let Some(row) = rows.next().map_err(|_| ())? {
            let value = row.get_ref(0).map_err(|_| ())?;
            let bytes = value.as_blob().map_err(|_| ())?;
            let snapshot = serde_json::from_slice(bytes).map_err(|_| ())?;
            snapshots.push(snapshot);
        }
        Ok(snapshots)
    }

    pub fn save(&mut self, snapshot: &Snapshot) -> Result<(), ()> {
        let sql = "INSERT INTO snapshots VALUES (?1, ?2)
                   ON CONFLICT(repository) DO UPDATE SET data = excluded.data
                   WHERE snapshots.data != excluded.data";
        let repository = snapshot.repo.common.as_os_str().as_encoded_bytes();
        let data = Zeroizing::new(serde_json::to_vec(snapshot).map_err(|_| ())?);

        self.db
            .execute(sql, params![repository, data.as_slice()])
            .map_err(|_| ())?;
        Ok(())
    }

    pub fn retain(&mut self, paths: &[PathBuf]) -> Result<(), ()> {
        let keep: HashSet<_> = paths
            .iter()
            .map(|path| path.as_os_str().as_encoded_bytes())
            .collect();
        let tx = self.db.transaction().map_err(|_| ())?;

        // Release the read cursor before removing rows in the same transaction.
        let repositories = {
            let sql = "SELECT repository FROM snapshots";
            let mut query = tx.prepare(sql).map_err(|_| ())?;
            let rows = query
                .query_map([], |row| row.get::<_, Vec<u8>>(0))
                .map_err(|_| ())?;
            rows.collect::<Result<Vec<_>, _>>().map_err(|_| ())?
        };

        for repository in repositories {
            if keep.contains(repository.as_slice()) {
                continue;
            }
            tx.execute("DELETE FROM snapshots WHERE repository=?1", [repository])
                .map_err(|_| ())?;
        }
        tx.commit().map_err(|_| ())
    }

    pub fn clear(&mut self) -> Result<(), ()> {
        self.db
            .execute("DELETE FROM snapshots", [])
            .map_err(|_| ())?;
        Ok(())
    }

    pub fn erase(self) -> Result<(), ()> {
        self.erase_with(|| keychain::delete(ACCOUNT))
    }

    fn erase_with(self, delete_key: impl FnOnce() -> Result<(), ()>) -> Result<(), ()> {
        self.db.close().map_err(|_| ())?;
        let root = self.lock.root.clone();
        for suffix in SIDECARS.into_iter().chain([""]) {
            let path = root.join(format!("{DATABASE}{suffix}"));
            match fs::remove_file(path) {
                Ok(()) => (),
                Err(error) if error.kind() == ErrorKind::NotFound => (),
                Err(_) => {
                    return Err(());
                }
            }
        }

        delete_key()?;
        self.lock.release()?;

        // Never recursively delete an unexpected file in the application folder.
        let _ = fs::remove_dir(&root);
        Ok(())
    }
}

#[cfg(test)]
mod tests;
