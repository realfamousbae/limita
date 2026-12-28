use std::fs::{DirBuilder, File, TryLockError};
use std::io::ErrorKind;
use std::os::unix::fs::{DirBuilderExt, MetadataExt, OpenOptionsExt};
use std::path::{Path, PathBuf};
use std::time::{Duration, Instant};

use super::LOCK_RETRY;

const GROUP_OR_OTHER_ACCESS: u32 = 0o077;

pub(super) struct Lock {
    pub root: PathBuf,
    directory: File,
    owner: u32,
}

impl Lock {
    pub fn acquire(root: &Path, wait: Duration) -> Result<Self, ()> {
        // A fresh Linux account may not have an XDG data directory yet.
        DirBuilder::new()
            .mode(0o700)
            .recursive(true)
            .create(root)
            .map_err(|_| ())?;

        let directory = File::options()
            .read(true)
            .custom_flags(libc::O_NOFOLLOW | libc::O_DIRECTORY)
            .open(root)
            .map_err(|_| ())?;
        let metadata = directory.metadata().map_err(|_| ())?;
        // SAFETY: geteuid has no preconditions or pointer arguments.
        let owner = unsafe { libc::geteuid() };
        if metadata.uid() != owner || metadata.mode() & GROUP_OR_OTHER_ACCESS != 0 {
            return Err(());
        }

        // A forked child can briefly retain the previous lock until exec.
        let deadline = Instant::now() + wait;
        loop {
            match directory.try_lock() {
                Ok(()) => {
                    break;
                }
                Err(TryLockError::WouldBlock) if Instant::now() < deadline => {
                    std::thread::sleep(LOCK_RETRY);
                }
                Err(_) => {
                    return Err(());
                }
            }
        }

        let root = root.canonicalize().map_err(|_| ())?;
        Ok(Self {
            root,
            directory,
            owner,
        })
    }

    pub fn exists(&self, path: &Path) -> Result<bool, ()> {
        let file = match path.symlink_metadata() {
            Ok(metadata) => metadata,
            Err(error) if error.kind() == ErrorKind::NotFound => {
                return Ok(false);
            }
            Err(_) => {
                return Err(());
            }
        };

        if !file.is_file() || file.uid() != self.owner || file.nlink() != 1 {
            return Err(());
        }
        if file.mode() & GROUP_OR_OTHER_ACCESS != 0 {
            return Err(());
        }
        Ok(true)
    }

    pub fn create(&self, path: &Path) -> Result<(), ()> {
        File::options()
            .write(true)
            .create_new(true)
            .mode(0o600)
            .open(path)
            .map_err(|_| ())?;
        Ok(())
    }

    pub fn release(self) -> Result<(), ()> {
        self.directory.unlock().map_err(|_| ())
    }
}
