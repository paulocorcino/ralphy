//! The read and write of the vault file: the body of an open vault, and every write of the
//! file under one lock.

use std::path::Path;
use std::sync::Mutex;

use age::pq;
use anyhow::{bail, Context};

use super::lock;
use crate::vault::body::Body;
use crate::vault::format::{self, VaultError};
use crate::vault::keystore::KeyStore;
use crate::vault::verbs::{read_optional, write_new, Written};
use crate::vault::FILE_NAME;

/// Why the body of a vault could not be read or written.
#[derive(Debug)]
pub(crate) enum BodyError {
    /// The checkout has no vault file.
    Missing,
    /// The key store keeps no identity for this vault.
    Closed,
    /// The file is not a vault the kept identity opens.
    Unreadable(VaultError),
    /// A read or a write of the disk failed.
    Disk(anyhow::Error),
}

/// One read-modify-write of a vault at a time in this daemon, so a verb and a capture never
/// lose each other's change.
static WRITES: Mutex<()> = Mutex::new(());

/// The body of the open vault of `checkout`.
pub(crate) fn read_open(checkout: &Path, keys: &KeyStore) -> Result<Body, BodyError> {
    load(checkout, keys).map(|(_, _, body)| body)
}

fn load(checkout: &Path, keys: &KeyStore) -> Result<(Vec<u8>, pq::Identity, Body), BodyError> {
    let path = checkout.join(FILE_NAME);
    let bytes = match std::fs::read(&path) {
        Ok(bytes) => bytes,
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => return Err(BodyError::Missing),
        Err(e) => {
            let e = anyhow::Error::new(e).context(format!("reading {}", path.display()));
            return Err(BodyError::Disk(e));
        }
    };
    let identity = keys
        .identity(checkout)
        .map_err(BodyError::Disk)?
        .ok_or(BodyError::Closed)?;
    let body = format::read_body(&bytes, &identity).map_err(BodyError::Unreadable)?;
    Ok((bytes, identity, body))
}

/// Runs `change` on the body of the open vault of `checkout`, and writes the vault file again
/// when the body changed.
pub(crate) fn change<T>(
    checkout: &Path,
    keys: &KeyStore,
    change: impl FnOnce(&mut Body) -> T,
) -> Result<(Body, T), BodyError> {
    let _one = lock(&WRITES);
    let (bytes, identity, mut body) = load(checkout, keys)?;
    let before = body.clone();
    let out = change(&mut body);
    if body != before {
        let written =
            format::write_body(&bytes, &identity, &body).map_err(BodyError::Unreadable)?;
        replace(&checkout.join(FILE_NAME), &bytes, &written).map_err(BodyError::Disk)?;
    }
    Ok((body, out))
}

/// Writes what `rewrite` makes of the bytes of the open vault of `checkout`, under the lock of
/// every vault write for the whole read and write, so a body written at the same time is kept.
pub(in crate::vault) fn rewrite(
    checkout: &Path,
    keys: &KeyStore,
    rewrite: impl FnOnce(&[u8], &pq::Identity) -> Result<Vec<u8>, VaultError>,
) -> Result<(), BodyError> {
    let _one = lock(&WRITES);
    let (bytes, identity, _) = load(checkout, keys)?;
    let written = rewrite(&bytes, &identity).map_err(BodyError::Unreadable)?;
    replace(&checkout.join(FILE_NAME), &bytes, &written).map_err(BodyError::Disk)
}

/// Writes `bytes` as the whole vault file of `checkout`, under the lock of every vault write:
/// a rename over the file it holds now, or a new file that never replaces one.
pub(in crate::vault) fn write_whole(checkout: &Path, bytes: &[u8]) -> anyhow::Result<()> {
    let _one = lock(&WRITES);
    let path = checkout.join(FILE_NAME);
    let Some(loaded) = read_optional(&path)? else {
        return match write_new(&path, bytes)? {
            Written::New => Ok(()),
            Written::AlreadyThere => bail!("{} appeared on the disk", path.display()),
        };
    };
    replace(&path, &loaded, bytes)
}

/// Replaces `path` with `bytes` when it still holds `loaded`: they go to a synced sibling file
/// that is then renamed over it, so a reader never sees half a vault.
pub(in crate::vault) fn replace(path: &Path, loaded: &[u8], bytes: &[u8]) -> anyhow::Result<()> {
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

// Windows refuses a rename briefly while another process holds the file open.
#[cfg(windows)]
fn rename_over(from: &Path, to: &Path) -> std::io::Result<()> {
    const TRIES: u32 = 5;
    let mut pause = std::time::Duration::from_millis(20);
    let mut tries = 1;
    loop {
        match std::fs::rename(from, to) {
            Err(e) if tries < TRIES && is_lock(&e) => {
                std::thread::sleep(pause);
                pause *= 2;
                tries += 1;
            }
            done => return done,
        }
    }
}

#[cfg(windows)]
fn is_lock(e: &std::io::Error) -> bool {
    e.kind() == std::io::ErrorKind::PermissionDenied || matches!(e.raw_os_error(), Some(5 | 32))
}

#[cfg(not(windows))]
fn rename_over(from: &Path, to: &Path) -> std::io::Result<()> {
    std::fs::rename(from, to)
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
