//! The write of a vault file: a synced sibling file renamed over it, when the vault still
//! holds what was read.

use std::path::Path;

use anyhow::{bail, Context};

/// The tries of one rename of the vault file.
const RENAME_TRIES: u32 = 5;

/// Replaces `path` with `bytes` when it still holds `loaded`: they go to a synced sibling file
/// that is then renamed over it, so a reader never sees half a vault.
pub(crate) fn replace(path: &Path, loaded: &[u8], bytes: &[u8]) -> anyhow::Result<()> {
    use std::io::Write;
    let tmp = crate::owner_only::temp_sibling(path)?;
    let written = std::fs::File::create_new(&tmp)
        .and_then(|mut file| file.write_all(bytes).and_then(|()| file.sync_all()))
        .with_context(|| format!("writing {}", tmp.display()))
        .and_then(|()| still_holds(path, loaded))
        .and_then(|()| {
            rename_over(&tmp, path).with_context(|| format!("writing {}", path.display()))
        });
    if written.is_err() {
        if let Err(rm) = std::fs::remove_file(&tmp) {
            tracing::warn!(error = %rm, "could not remove {}", tmp.display());
        }
    }
    written
}

/// Fails when `path` no longer holds `loaded`: another process, such as a `git pull`, replaced
/// the vault since it was read. The write is dropped; the next nudge or scan reads the new body.
fn still_holds(path: &Path, loaded: &[u8]) -> anyhow::Result<()> {
    let now = std::fs::read(path).with_context(|| format!("reading {}", path.display()))?;
    if now != loaded {
        bail!(
            "{} changed on the disk; this write is dropped",
            path.display()
        );
    }
    Ok(())
}

/// Renames `from` over `to`. On Windows another process (an antivirus, the indexer) may hold a
/// handle on `to` for a moment, and the rename is refused; it is tried again a few times.
fn rename_over(from: &Path, to: &Path) -> std::io::Result<()> {
    let mut pause = std::time::Duration::from_millis(20);
    for _ in 1..RENAME_TRIES {
        match std::fs::rename(from, to) {
            Err(e) if is_held_by_another_process(&e) => std::thread::sleep(pause),
            done => return done,
        }
        pause *= 2;
    }
    std::fs::rename(from, to)
}

/// Access denied (5) or a sharing violation (32): a handle another process holds.
#[cfg(windows)]
fn is_held_by_another_process(e: &std::io::Error) -> bool {
    e.kind() == std::io::ErrorKind::PermissionDenied || matches!(e.raw_os_error(), Some(5 | 32))
}

#[cfg(not(windows))]
fn is_held_by_another_process(_: &std::io::Error) -> bool {
    false
}

#[cfg(test)]
#[cfg(windows)]
mod tests {
    use std::os::windows::fs::OpenOptionsExt;
    use std::time::Duration;

    use super::replace;

    /// `FILE_SHARE_READ` only: the handle refuses a rename over the file, as an indexer's does.
    const SHARE_READ: u32 = 1;

    #[test]
    fn a_rename_refused_for_a_moment_by_another_handle_is_tried_again() {
        let dir = tempfile::tempdir().expect("a temp folder");
        let path = dir.path().join("vault");
        std::fs::write(&path, b"the vault as it was read").expect("the vault");
        let held = std::fs::OpenOptions::new()
            .read(true)
            .share_mode(SHARE_READ)
            .open(&path)
            .expect("a handle that refuses a rename");
        let holder = std::thread::spawn(move || {
            std::thread::sleep(Duration::from_millis(40));
            drop(held);
        });
        replace(&path, b"the vault as it was read", b"the new body").expect("it writes");
        holder.join().expect("the holder ends");
        assert_eq!(std::fs::read(&path).expect("it reads"), b"the new body");
    }
}
