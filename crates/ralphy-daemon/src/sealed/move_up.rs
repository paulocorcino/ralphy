//! The move up (ADR-0109 D4a): a store whose key is weak gets a new store key under a stronger
//! mechanism, once one works on this host. The new key is on disk before a file names it, and
//! it replaces the old one last, so each file always has its key: a stop loses nothing, and the
//! next start goes on.

use std::collections::BTreeSet;
use std::path::{Path, PathBuf};
use std::sync::Arc;

use anyhow::{bail, Context, Result};
use zeroize::Zeroizing;

use super::error::{Reason, SealedError, StoreKeyError};
use super::lock::StoreLock;
use super::mechanism::Mechanism;
use super::record::Record;
use super::secret::{self, Secret};
use super::store_key::{self, KeyId, NewKey, StoreKey};
use super::{blob, ProtectionLevel};
use crate::owner_only;

/// Moves the store of `lock` from `key` to a stronger key of `mechanisms`, or ends a move that
/// stopped. Returns the protection level that the store then has. With an error, `key` is still
/// the store key. `reached` is called after each write: a test stops there.
pub(super) fn run(
    lock: &StoreLock<'_>,
    (key, record): (&StoreKey, &mut Record),
    mechanisms: &[Mechanism],
    reached: &mut dyn FnMut(),
) -> Result<ProtectionLevel> {
    let level = key.mechanism().level();
    let Some(stronger) = key.mechanism().stronger(mechanisms) else {
        return Ok(level);
    };
    let store = lock.store();
    let next = match stopped_move(store, key)? {
        Some(next) => next,
        None => match new_key(store, key, stronger, reached)? {
            Some(next) => next,
            None => return Ok(level),
        },
    };
    let left = seal_again(store, key, &next, reached)?;
    ask_for_a_new_token(lock, record, reached)?;
    sync_folders(store)?;
    owner_only::rename_over(&store_key::next_path_in(store), &store_key::path_in(store))
        .context("replacing the file store-key")?;
    reached();
    for error in left {
        tracing::warn!(%error, "a secret did not open with the old store key, and stays as it is");
    }
    let level = next.mechanism().level();
    tracing::info!(?level, "the secrets are sealed with a stronger store key");
    Ok(level)
}

/// The key of a move that stopped. One that does not open is deleted when no file names it.
fn stopped_move(store: &Path, key: &StoreKey) -> Result<Option<Arc<StoreKey>>> {
    match store_key::open_next(store) {
        Ok(next) => Ok(next),
        Err(e @ StoreKeyError::Read(_)) => Err(e.into()),
        Err(e) => {
            let next = store_key::next_id(store)?;
            if let Some(secret) = first_sealed_by(store, next, key.id())? {
                bail!("the file store-key.next does not open, and the {secret} needs it: {e}");
            }
            let path = store_key::next_path_in(store);
            std::fs::remove_file(&path).with_context(|| format!("deleting {}", path.display()))?;
            Ok(None)
        }
    }
}

/// A secret that the key `next` can have sealed. With no id for that key, it is any file that
/// `current` did not seal.
fn first_sealed_by(store: &Path, next: Option<KeyId>, current: KeyId) -> Result<Option<Secret>> {
    let can_name = |file: &[u8]| match blob::key_id(file) {
        Ok(id) => next.map_or(id != current, |next| id == next),
        Err(reason) => matches!(reason, Reason::UnknownFormat),
    };
    for secret in every_secret(store)? {
        if sealed_file(store, &secret)?.is_some_and(|file| can_name(&file)) {
            return Ok(Some(secret));
        }
    }
    Ok(None)
}

/// A key under the first of `stronger` that works, in the file `store-key.next`. Each secret was
/// read and sealed in memory before that first write; a key that does not open leaves no file.
fn new_key(
    store: &Path,
    key: &StoreKey,
    stronger: &[Mechanism],
    reached: &mut dyn FnMut(),
) -> Result<Option<Arc<StoreKey>>> {
    let Some(new) = NewKey::under(stronger)? else {
        return Ok(None);
    };
    Work::read(store, key, new.key())?;
    let path = store_key::next_path_in(store);
    new.write(&path)?;
    reached();
    match store_key::open_next(store).and_then(|read| new.checked(read)) {
        Ok(next) => Ok(Some(next)),
        Err(e) => {
            std::fs::remove_file(&path)
                .with_context(|| format!("deleting {}, after: {e}", path.display()))?;
            Err(e).context("the new store key does not open")
        }
    }
}

/// Seals each file of `key` again with `next`, until none names `key`, and returns the secrets
/// that `key` does not open.
fn seal_again(
    store: &Path,
    key: &StoreKey,
    next: &StoreKey,
    reached: &mut dyn FnMut(),
) -> Result<Vec<SealedError>> {
    // A vault sets an identity aside with a rename and no lock, so one listing can miss it.
    const PASSES: usize = 5;
    for _ in 0..PASSES {
        let work = Work::read(store, key, next)?;
        if work.files.is_empty() {
            return Ok(work.left);
        }
        for (path, file) in work.files {
            super::write_file(&path, &file).map_err(anyhow::Error::msg)?;
            reached();
        }
    }
    bail!("the files of the secrets change all the time")
}

/// What is left to do for a move from one key to the next.
#[derive(Default)]
struct Work {
    /// The path of each file that the old key sealed, and its value sealed with the next key.
    files: Vec<(PathBuf, Vec<u8>)>,
    /// The secrets that the old key does not open either.
    left: Vec<SealedError>,
}

impl Work {
    /// Reads every secret of `store`. A folder or a file that cannot be read is an error: a file
    /// that is missed here is lost with the old key.
    fn read(store: &Path, key: &StoreKey, next: &StoreKey) -> Result<Work> {
        let mut work = Work::default();
        for secret in every_secret(store)? {
            let Some(file) = sealed_file(store, &secret)? else {
                continue;
            };
            match sealed_for(&file, &secret, key, next) {
                Ok(None) => {}
                Ok(Some(file)) => work.files.push((secret.path_in(store), file)),
                // No start opens these with the old key.
                Err(reason @ (Reason::OtherStoreKey | Reason::Damaged)) => {
                    work.left.push(SealedError::new(&secret, reason));
                }
                Err(reason) => return Err(SealedError::new(&secret, reason).into()),
            }
        }
        Ok(work)
    }
}

/// `file`, the sealed file of `secret`, sealed with `next`; `None` when it is already.
fn sealed_for(
    file: &[u8],
    secret: &Secret,
    key: &StoreKey,
    next: &StoreKey,
) -> Result<Option<Vec<u8>>, Reason> {
    if blob::key_id(file)? == next.id() {
        return blob::open(next, secret, file).map(|_| None);
    }
    let value = blob::open(key, secret, file)?;
    let sealed = blob::seal(next, secret, &value)?;
    match blob::open(next, secret, &sealed) {
        Ok(opened) if opened == value => Ok(Some(sealed)),
        _ => Err(Reason::Write("the new file does not open".to_owned())),
    }
}

/// Every secret that `store` can hold. Unlike [`secret::every_in`], a folder that cannot be
/// listed is an error.
fn every_secret(store: &Path) -> Result<Vec<Secret>> {
    let mut secrets = secret::ONE_PER_STORE.to_vec();
    for listed in [
        secret::vault_identities(store),
        secret::peer_tokens(store),
        secret::peer_key_passphrases(store),
    ] {
        secrets.extend(listed.map_err(anyhow::Error::msg)?);
    }
    Ok(secrets)
}

/// The file of `secret`, when it is there and sealed. A plain one is sealed after the move.
fn sealed_file(store: &Path, secret: &Secret) -> Result<Option<Zeroizing<Vec<u8>>>> {
    let file = super::read_if_present(&secret.path_in(store)).map_err(anyhow::Error::msg)?;
    Ok(file.filter(|file| blob::is_sealed(file)))
}

/// A copy of the store made before the move holds the daemon token under the weak key. A token
/// whose kind is not sealed for good yet gets its mark there.
fn ask_for_a_new_token(
    lock: &StoreLock<'_>,
    record: &mut Record,
    reached: &mut dyn FnMut(),
) -> Result<()> {
    let kind = Secret::DaemonToken.kind();
    if !record.names(kind) || record.waits(kind) {
        return Ok(());
    }
    let waiting = record.with_waiting(kind);
    waiting.write(lock).map_err(anyhow::Error::msg)?;
    *record = waiting;
    reached();
    Ok(())
}

/// Puts the renames of the secrets on the disk before the old key goes: after a power failure,
/// an old file with no old key would be lost.
fn sync_folders(store: &Path) -> Result<()> {
    let secrets = every_secret(store)?;
    let folders: BTreeSet<PathBuf> = secrets
        .iter()
        .filter_map(|secret| Some(secret.path_in(store).parent()?.to_path_buf()))
        .collect();
    folders.iter().try_for_each(|folder| sync_folder(folder))
}

#[cfg(unix)]
fn sync_folder(folder: &Path) -> Result<()> {
    use std::io::ErrorKind;
    match std::fs::File::open(folder).and_then(|open| open.sync_all()) {
        Ok(()) => Ok(()),
        // The folder does not exist, or its file system has no sync of a folder.
        Err(e)
            if matches!(
                e.kind(),
                ErrorKind::NotFound | ErrorKind::InvalidInput | ErrorKind::Unsupported
            ) =>
        {
            Ok(())
        }
        Err(e) => Err(e).with_context(|| format!("syncing {}", folder.display())),
    }
}

/// NTFS keeps the order of its renames in its journal, and Windows gives no sync of a folder.
#[cfg(not(unix))]
#[expect(
    clippy::unnecessary_wraps,
    reason = "one signature across systems: the unix arm can fail"
)]
fn sync_folder(_folder: &Path) -> Result<()> {
    Ok(())
}
