//! One tray per account: a lock file in the store, and a request file a
//! second tray leaves for the first (ADR-0097 D3).

use std::fs::{File, OpenOptions, TryLockError};
use std::io::ErrorKind;
use std::path::{Path, PathBuf};

use anyhow::{Context, Result};

const LOCK: &str = "tray.lock";
const OPEN_REQUEST: &str = "tray-open-request";

/// Which tray of the account this one is.
#[derive(Debug)]
pub(crate) enum Acquired {
    /// The only tray: it holds the lock while the guard lives.
    First(Guard),
    /// Another tray holds the lock; this one left it a request to open the window.
    Second,
}

/// The held lock of the first tray.
#[derive(Debug)]
pub(crate) struct Guard {
    _lock: File,
    request: PathBuf,
}

/// Take the tray lock of `store`, or ask the tray that holds it to open the window.
pub(crate) fn acquire(store: &Path) -> Result<Acquired> {
    std::fs::create_dir_all(store)
        .with_context(|| format!("creating the store {}", store.display()))?;
    let path = store.join(LOCK);
    let lock = OpenOptions::new()
        .create(true)
        .truncate(false)
        .write(true)
        .open(&path)
        .with_context(|| format!("opening {}", path.display()))?;
    let request = store.join(OPEN_REQUEST);
    match lock.try_lock() {
        Ok(()) => Ok(Acquired::First(Guard {
            _lock: lock,
            request,
        })),
        Err(TryLockError::WouldBlock) => {
            std::fs::write(&request, b"")
                .with_context(|| format!("writing {}", request.display()))?;
            Ok(Acquired::Second)
        }
        Err(TryLockError::Error(e)) => {
            Err(e).with_context(|| format!("locking {}", path.display()))
        }
    }
}

/// Whether a tray holds the lock of `store`.
pub(crate) fn is_held(store: &Path) -> Result<bool> {
    let path = store.join(LOCK);
    let lock = match OpenOptions::new().write(true).open(&path) {
        Ok(lock) => lock,
        Err(e) if e.kind() == ErrorKind::NotFound => return Ok(false),
        Err(e) => return Err(e).with_context(|| format!("opening {}", path.display())),
    };
    match lock.try_lock() {
        Ok(()) => Ok(false),
        Err(TryLockError::WouldBlock) => Ok(true),
        Err(TryLockError::Error(e)) => {
            Err(e).with_context(|| format!("locking {}", path.display()))
        }
    }
}

impl Guard {
    /// Whether a second tray asked to open the window since the last call.
    pub(crate) fn take_open_request(&self) -> Result<bool> {
        match std::fs::remove_file(&self.request) {
            Ok(()) => Ok(true),
            Err(e) if e.kind() == ErrorKind::NotFound => Ok(false),
            Err(e) => Err(e).with_context(|| format!("removing {}", self.request.display())),
        }
    }
}

#[cfg(test)]
mod tests;
