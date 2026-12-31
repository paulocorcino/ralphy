//! Files that more than one `ralphy` process writes: the rename that puts a
//! new version in place, and the lock from the read to the write.

use std::fs::{File, OpenOptions, TryLockError};
use std::path::Path;
use std::time::{Duration, Instant};

use anyhow::{bail, Context, Result};

/// How long a writer waits for another one. A write takes some milliseconds;
/// [`rename_over`] can add 1.3 s.
pub const LOCK_LIMIT: Duration = Duration::from_secs(3);

/// Holds the exclusive lock of the file at `path` against other processes and
/// threads, until the returned file is dropped. The lock is on `<path>.lock`,
/// which stays on disk, and its folder must exist. The system ends the lock
/// of a process that dies. It is not reentrant.
pub fn lock_beside(path: &Path) -> Result<File> {
    lock_beside_within(path, LOCK_LIMIT)
}

/// [`lock_beside`], which fails when another writer holds the lock for all of
/// `limit`.
pub fn lock_beside_within(path: &Path, limit: Duration) -> Result<File> {
    let mut lock = path.as_os_str().to_owned();
    lock.push(".lock");
    let file = OpenOptions::new()
        .write(true)
        .create(true)
        .truncate(false)
        .open(&lock)
        .with_context(|| format!("opening {}", lock.display()))?;
    if !lock_within(&file, limit).with_context(|| format!("locking {}", lock.display()))? {
        bail!(
            "another command still changes {}; try again",
            path.display()
        );
    }
    Ok(file)
}

/// Waits up to `limit` for the exclusive lock of `file`; `false` when another
/// handle still holds it.
pub fn lock_within(file: &File, limit: Duration) -> std::io::Result<bool> {
    let until = Instant::now() + limit;
    loop {
        match file.try_lock() {
            Ok(()) => return Ok(true),
            Err(TryLockError::WouldBlock) if Instant::now() < until => {
                std::thread::sleep(Duration::from_millis(50));
            }
            Err(TryLockError::WouldBlock) => return Ok(false),
            Err(TryLockError::Error(e)) => return Err(e),
        }
    }
}

/// Renames `from` over `to`, trying again while another process holds `to` open for a moment.
#[cfg(windows)]
pub fn rename_over(from: &Path, to: &Path) -> std::io::Result<()> {
    // 7 tries, 1.3 s of pauses: 5 tries (0.3 s) failed once under load in the tests (#1278).
    const TRIES: u32 = 7;
    let mut pause = Duration::from_millis(20);
    let mut tries = 1;
    loop {
        match std::fs::rename(from, to) {
            Err(e) if tries < TRIES && is_brief_lock(&e) => {
                std::thread::sleep(pause);
                pause *= 2;
                tries += 1;
            }
            done => return done,
        }
    }
}

/// Windows refuses a rename with access denied (5) or a sharing violation (32) while an
/// indexer or a scanner holds the file open.
#[cfg(windows)]
fn is_brief_lock(e: &std::io::Error) -> bool {
    e.kind() == std::io::ErrorKind::PermissionDenied || matches!(e.raw_os_error(), Some(5 | 32))
}

/// Renames `from` over `to`.
#[cfg(not(windows))]
pub fn rename_over(from: &Path, to: &Path) -> std::io::Result<()> {
    std::fs::rename(from, to)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_held_lock_is_refused_after_the_limit_and_free_when_dropped() {
        let dir = tempfile::tempdir().expect("a temp folder");
        let path = dir.path().join("a.toml");
        let held = lock_beside(&path).expect("the first lock");
        let refused = lock_beside_within(&path, Duration::ZERO).expect_err("it is held");
        assert!(refused.to_string().contains("try again"), "{refused}");
        drop(held);
        lock_beside_within(&path, Duration::ZERO).expect("it is free");
    }
}
