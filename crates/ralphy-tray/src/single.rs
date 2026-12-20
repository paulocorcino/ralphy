//! One tray per account: a lock file in the store, and the request files another
//! process leaves for the tray that holds it (ADR-0097 D3, D24).

use std::fs::{File, OpenOptions, TryLockError};
use std::io::ErrorKind;
use std::path::{Path, PathBuf};

use anyhow::{Context, Result};

const LOCK: &str = "tray.lock";
const OPEN_REQUEST: &str = "tray-open-request";
const EXIT_REQUEST: &str = "tray-exit-request";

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
    open_request: PathBuf,
    exit_request: PathBuf,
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
    let open_request = store.join(OPEN_REQUEST);
    match lock.try_lock() {
        Ok(()) => {
            let guard = Guard {
                _lock: lock,
                open_request,
                exit_request: store.join(EXIT_REQUEST),
            };
            // One left for an earlier tray does not end this one.
            guard.take_exit_request()?;
            Ok(Acquired::First(guard))
        }
        Err(TryLockError::WouldBlock) => {
            std::fs::write(&open_request, b"")
                .with_context(|| format!("writing {}", open_request.display()))?;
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

/// Ask the tray that holds the lock of `store` to exit.
pub(crate) fn request_exit(store: &Path) -> Result<()> {
    let request = store.join(EXIT_REQUEST);
    std::fs::write(&request, b"").with_context(|| format!("writing {}", request.display()))
}

/// Take back a request to exit that no tray answered.
pub(crate) fn withdraw_exit(store: &Path) -> Result<()> {
    take(&store.join(EXIT_REQUEST)).map(drop)
}

/// Remove a request file; whether it was there.
fn take(request: &Path) -> Result<bool> {
    match std::fs::remove_file(request) {
        Ok(()) => Ok(true),
        Err(e) if e.kind() == ErrorKind::NotFound => Ok(false),
        Err(e) => Err(e).with_context(|| format!("removing {}", request.display())),
    }
}

impl Guard {
    /// Whether a second tray asked to open the window since the last call.
    pub(crate) fn take_open_request(&self) -> Result<bool> {
        take(&self.open_request)
    }

    /// Whether another process asked this tray to exit since the last call.
    pub(crate) fn take_exit_request(&self) -> Result<bool> {
        take(&self.exit_request)
    }
}

#[cfg(test)]
mod tests;
