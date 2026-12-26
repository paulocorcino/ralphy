//! The lock on the generations of the peer key in one store.

use std::fs::{File, OpenOptions, TryLockError};
use std::path::Path;
use std::time::{Duration, Instant};

use anyhow::{bail, Context, Result};

use super::generation;
use crate::owner_only;

/// Held while a generation is made or deleted, against other processes and
/// threads, until it is dropped.
///
/// Lock order, for every caller: this lock first, then the lock of the store
/// (`sealed::StoreLock`). `ralphy host add` holds this one while it seals the
/// passphrase, so a run that holds the store lock must never wait for this one.
pub(crate) struct KeyLock<'a> {
    store: &'a Path,
    file: File,
}

impl<'a> KeyLock<'a> {
    pub(super) fn take(store: &'a Path) -> Result<KeyLock<'a>> {
        let lock = KeyLock::open(store)?;
        lock.file.lock().context("locking the SSH key of Ralphy")?;
        Ok(lock)
    }

    /// [`KeyLock::take`], which fails when another process holds the lock for
    /// all of `limit`.
    pub(super) fn take_within(store: &'a Path, limit: Duration) -> Result<KeyLock<'a>> {
        let until = Instant::now() + limit;
        let lock = KeyLock::open(store)?;
        loop {
            match lock.file.try_lock() {
                Ok(()) => return Ok(lock),
                Err(TryLockError::WouldBlock) if Instant::now() < until => {
                    std::thread::sleep(Duration::from_millis(50));
                }
                Err(TryLockError::WouldBlock) => {
                    bail!("another command of Ralphy still changes the SSH key of Ralphy")
                }
                Err(TryLockError::Error(e)) => {
                    return Err(e).context("locking the SSH key of Ralphy")
                }
            }
        }
    }

    fn open(store: &'a Path) -> Result<KeyLock<'a>> {
        let folder = generation::folder(store);
        owner_only::create_owner_only_dir(&folder)?;
        let path = folder.join("peer-key.lock");
        let file = OpenOptions::new()
            .write(true)
            .create(true)
            .truncate(false)
            .open(&path)
            .with_context(|| format!("opening {}", path.display()))?;
        Ok(KeyLock { store, file })
    }

    pub(super) fn store(&self) -> &'a Path {
        self.store
    }
}
