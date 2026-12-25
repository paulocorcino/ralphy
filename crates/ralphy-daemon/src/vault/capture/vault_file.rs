//! The read and write of the vault file: the body of an open vault, and every write of the
//! file under one lock.

use std::path::Path;
use std::sync::Mutex;

use age::pq;
use anyhow::{bail, Context};

use super::lock;
use crate::owner_only::{rename_over, temp_sibling};
use crate::vault::body::Body;
use crate::vault::format::{self, VaultError};
use crate::vault::keystore::KeyStore;
use crate::vault::relay;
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
    /// The vault file differs from the copy this daemon last wrote: it changed outside it.
    Changed,
    /// The vault file is gone, and the copy this daemon last wrote is kept.
    Gone,
}

/// One read-modify-write of a vault at a time in this daemon, so a verb and a capture never
/// lose each other's change. A read takes it too: the vault file and its kept copy change
/// together under it.
static WRITES: Mutex<()> = Mutex::new(());

/// The body of the open vault of `checkout`.
pub(crate) fn read_open(checkout: &Path, keys: &KeyStore) -> Result<Body, BodyError> {
    let _one = lock(&WRITES);
    load(checkout, keys).map(|(_, _, body)| body)
}

/// The bytes of the vault file of `checkout` when they are the ones this daemon last wrote
/// (ADR-0092 D2c). A vault with no kept copy, made before the copy was kept, is adopted.
pub(crate) fn read_checked(checkout: &Path, keys: &KeyStore) -> Result<Vec<u8>, BodyError> {
    let _one = lock(&WRITES);
    checked(checkout, keys)
}

fn checked(checkout: &Path, keys: &KeyStore) -> Result<Vec<u8>, BodyError> {
    let root = read_optional(&checkout.join(FILE_NAME)).map_err(BodyError::Disk)?;
    let last = keys.last_path(checkout).map_err(BodyError::Disk)?;
    let kept = read_optional(&last).map_err(BodyError::Disk)?;
    match (root, kept) {
        (None, None) => Err(BodyError::Missing),
        (Some(root), None) => {
            keys.keep_last(checkout, &root).map_err(BodyError::Disk)?;
            Ok(root)
        }
        (Some(root), Some(kept)) if root == kept => Ok(root),
        (Some(_), Some(kept)) => {
            tracing::info!(vault_id = ?id_of(&kept), "the vault file changed outside the daemon");
            Err(BodyError::Changed)
        }
        (None, Some(kept)) => {
            tracing::info!(vault_id = ?id_of(&kept), "the vault file is gone");
            Err(BodyError::Gone)
        }
    }
}

/// The vault id in the header of `bytes`, for a log line.
fn id_of(bytes: &[u8]) -> Option<String> {
    format::vault_id(bytes)
        .ok()
        .flatten()
        .map(|id| id.to_string())
}

fn load(checkout: &Path, keys: &KeyStore) -> Result<(Vec<u8>, pq::Identity, Body), BodyError> {
    let bytes = checked(checkout, keys)?;
    let identity = keys
        .open_identity(checkout)
        .map_err(BodyError::Disk)?
        .ok_or(BodyError::Closed)?;
    match format::read_body(&bytes, &identity) {
        Ok(body) => Ok((bytes, identity, body)),
        Err(e) => match take_back(checkout, keys, &bytes)? {
            Some((old, body)) => Ok((bytes, old, body)),
            None => Err(BodyError::Unreadable(e)),
        },
    }
}

/// The identity set aside, kept again when it opens the vault in `bytes`: a replacement of the
/// identity stopped before it wrote the vault file.
fn take_back(
    checkout: &Path,
    keys: &KeyStore,
    bytes: &[u8],
) -> Result<Option<(pq::Identity, Body)>, BodyError> {
    let old = match keys.old_identity(checkout) {
        Ok(Some(old)) => old,
        Ok(None) => return Ok(None),
        Err(e) => {
            tracing::warn!(
                error = format!("{e:#}"),
                "an identity set aside does not open"
            );
            return Ok(None);
        }
    };
    let Ok(body) = format::read_body(bytes, &old) else {
        return Ok(None);
    };
    keys.take_back(checkout).map_err(BodyError::Disk)?;
    tracing::info!("the identity of a vault that was not replaced to the end is kept again");
    Ok(Some((old, body)))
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
        replace_kept(checkout, keys, &bytes, &written).map_err(BodyError::Disk)?;
        crate::vault::cloud::schedule::changed(checkout);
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
    replace_kept(checkout, keys, &bytes, &written).map_err(BodyError::Disk)
}

/// Gives the open vault of `checkout` a new identity, locked by `password`, unless it was
/// replaced before or a conflict set one aside; `true` when it did (ADR-0109 D6). The old
/// identity stays set aside, and the caller deletes it. A vault that cannot be written keeps
/// its identity.
pub(in crate::vault) fn replace_identity(
    checkout: &Path,
    keys: &KeyStore,
    password: &str,
) -> Result<bool, BodyError> {
    replace_identity_proved(checkout, keys, password, opens_again)
}

/// [`replace_identity`] with `proof`, the check that the vault file on the disk opens.
pub(in crate::vault) fn replace_identity_proved(
    checkout: &Path,
    keys: &KeyStore,
    password: &str,
    proof: fn(&Path, &str) -> Result<(), BodyError>,
) -> Result<bool, BodyError> {
    let _one = lock(&WRITES);
    let (bytes, old, body) = load(checkout, keys)?;
    if format::identity_was_replaced(&bytes).map_err(BodyError::Unreadable)?
        || keys
            .old_identity(checkout)
            .map_err(BodyError::Disk)?
            .is_some()
    {
        return Ok(false);
    }
    let new = format::replace_identity(&bytes, &body, password).map_err(BodyError::Unreadable)?;
    relay::end_checkout(keys, checkout)
        .and_then(|()| keys.replace(checkout, &old, &new.identity))
        .and_then(|()| write_or_undo(checkout, keys, &bytes, &new.bytes))
        .map_err(BodyError::Disk)?;
    crate::vault::cloud::schedule::changed(checkout);
    proof(checkout, password)?;
    Ok(true)
}

/// Writes `bytes`, a vault with a new identity, over `loaded`. After a failure the vault file is
/// `loaded` and its identity is kept again; when that fails too, both identities stay.
pub(in crate::vault) fn write_or_undo(
    checkout: &Path,
    keys: &KeyStore,
    loaded: &[u8],
    bytes: &[u8],
) -> anyhow::Result<()> {
    let written = replace_kept(checkout, keys, loaded, bytes);
    if written.is_err() {
        let path = checkout.join(FILE_NAME);
        // The vault file can be written and its kept copy not.
        if read_optional(&path)?.as_deref() == Some(bytes) {
            replace(&path, bytes, loaded).context("writing the vault back")?;
        }
        keys.take_back(checkout)?;
    }
    written
}

/// Reads the vault file of `checkout` from the disk and opens it with `password`.
fn opens_again(checkout: &Path, password: &str) -> Result<(), BodyError> {
    let path = checkout.join(FILE_NAME);
    let bytes = read_optional(&path)
        .map_err(BodyError::Disk)?
        .ok_or(BodyError::Gone)?;
    format::open(&bytes, password).map_err(BodyError::Unreadable)?;
    Ok(())
}

/// Writes `bytes` as the whole vault file of `checkout`, and as its kept copy, under the lock
/// of every vault write: a rename over the file it holds now, or a new file that never
/// replaces one.
pub(in crate::vault) fn write_whole(
    checkout: &Path,
    keys: &KeyStore,
    bytes: &[u8],
) -> anyhow::Result<()> {
    let _one = lock(&WRITES);
    write_root(checkout, bytes)?;
    keys.keep_last(checkout, bytes)
}

fn write_root(checkout: &Path, bytes: &[u8]) -> anyhow::Result<()> {
    let path = checkout.join(FILE_NAME);
    let Some(loaded) = read_optional(&path)? else {
        return match write_new(&path, bytes)? {
            Written::New => Ok(()),
            Written::AlreadyThere => bail!("{} appeared on the disk", path.display()),
        };
    };
    replace(&path, &loaded, bytes)
}

/// Writes `bytes` as the vault file of `checkout` only when it has none, under the lock of
/// every vault write; a vault that is there is left as it was.
pub(in crate::vault) fn write_first(
    checkout: &Path,
    keys: &KeyStore,
    bytes: &[u8],
) -> anyhow::Result<Written> {
    let _one = lock(&WRITES);
    let written = write_new(&checkout.join(FILE_NAME), bytes)?;
    if written == Written::New {
        keys.keep_last(checkout, bytes)?;
    }
    Ok(written)
}

/// Replaces the vault file of `checkout` with `bytes` when it still holds `loaded`, and keeps
/// `bytes` as its copy, under the lock of every vault write.
pub(in crate::vault) fn write_over(
    checkout: &Path,
    keys: &KeyStore,
    loaded: &[u8],
    bytes: &[u8],
) -> anyhow::Result<()> {
    let _one = lock(&WRITES);
    replace_kept(checkout, keys, loaded, bytes)
}

/// Keeps the vault file at the root of `checkout` as the one this daemon last wrote; with no
/// file there, the kept copy is deleted.
pub(in crate::vault) fn keep_root(checkout: &Path, keys: &KeyStore) -> anyhow::Result<()> {
    let _one = lock(&WRITES);
    match read_optional(&checkout.join(FILE_NAME))? {
        Some(root) => keys.keep_last(checkout, &root),
        None => keys.forget_last(checkout),
    }
}

/// Writes the kept copy of the vault of `checkout` back at its root; `false` when no copy is
/// kept.
pub(in crate::vault) fn put_back(checkout: &Path, keys: &KeyStore) -> anyhow::Result<bool> {
    let _one = lock(&WRITES);
    let Some(kept) = read_optional(&keys.last_path(checkout)?)? else {
        return Ok(false);
    };
    write_root(checkout, &kept)?;
    Ok(true)
}

fn replace_kept(
    checkout: &Path,
    keys: &KeyStore,
    loaded: &[u8],
    bytes: &[u8],
) -> anyhow::Result<()> {
    replace(&checkout.join(FILE_NAME), loaded, bytes)?;
    keys.keep_last(checkout, bytes)
}

/// Replaces `path` with `bytes` when it still holds `loaded`: they go to a synced sibling file
/// that is then renamed over it, so a reader never sees half a vault.
pub(in crate::vault) fn replace(path: &Path, loaded: &[u8], bytes: &[u8]) -> anyhow::Result<()> {
    use std::io::Write;
    let tmp = temp_sibling(path)?;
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
