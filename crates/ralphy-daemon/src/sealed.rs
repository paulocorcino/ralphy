//! The secrets of the store, sealed to this account on this host (ADR-0109).
//!
//! One **store key** per store encrypts each **sealed secret**, and the operating system
//! protects the store key where it can. No other code reads or writes a file of [`Secret`].
//! A store with no store key keeps its secrets in plain owner-only files, until the record of
//! the **first sealing** names their kind: from then on a plain file is an error.

mod advice;
mod blob;
mod error;
mod first;
mod kept;
mod leftover;
mod level;
mod lock;
mod mechanism;
mod move_up;
mod record;
mod remove;
mod secret;
mod settings;
mod store_key;
mod sync;

use std::io::{Read, Write};
use std::path::Path;
use std::sync::Arc;

use anyhow::Context;
use zeroize::Zeroizing;

pub use error::{Reason, RecordError, SealedError, StoreKeyError, WindowsAccountError};
pub use first::FirstSealing;
pub(crate) use kept::{Closed, KEPT};
pub(crate) use lock::StoreLock;
#[cfg(test)]
pub(crate) use mechanism::windows_binary::fake::Scene;
pub use remove::remove_sealed;
pub(crate) use remove::remove_sealed_at;
pub(crate) use secret::peer_key_passphrases;
pub use secret::Secret;
pub use settings::{Taken, TokenInSettings};

use crate::owner_only;
use mechanism::Mechanism;
use store_key::StoreKey;

/// How a store protects its sealed secrets (ADR-0109 D7).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ProtectionLevel {
    /// The operating system protects the store key for this account.
    System,
    /// The store key opens only with values of this machine, which other files of it hold.
    ThisMachine,
    /// The store key is only closed to other accounts: a copy opens anywhere.
    OwnerOnly,
}

/// The plain bytes of `secret` in `store`; `None` only when its file does not exist.
pub fn open_sealed(
    store: &Path,
    secret: &Secret,
) -> Result<Option<Zeroizing<Vec<u8>>>, SealedError> {
    open_sealed_at(&secret.path_in(store), secret)
}

/// [`open_sealed`] for a caller that has the path of the file.
pub(crate) fn open_sealed_at(
    path: &Path,
    secret: &Secret,
) -> Result<Option<Zeroizing<Vec<u8>>>, SealedError> {
    noted(path, secret, open(path, secret))
}

/// `read`, what a read of `secret` at `path` gave, after the daemon kept whether it opens.
fn noted<T>(path: &Path, secret: &Secret, read: Result<T, Reason>) -> Result<T, SealedError> {
    let store = secret.store_of(path);
    match &read {
        Ok(_) => KEPT.opened(store, secret),
        Err(reason) => KEPT.failed(store, secret, reason),
    }
    read.map_err(|reason| SealedError::new(secret, reason))
}

/// Keeps `bytes` as the value of `secret` in `store`: sealed when the store has a store key,
/// in a plain owner-only file when it has none and the first sealing did not reach this kind.
pub fn seal_owner_only(store: &Path, secret: &Secret, bytes: &[u8]) -> Result<(), SealedError> {
    seal_owner_only_at(&secret.path_in(store), secret, bytes)
}

/// [`seal_owner_only`] for a caller that has the path of the file.
pub(crate) fn seal_owner_only_at(
    path: &Path,
    secret: &Secret,
    bytes: &[u8],
) -> Result<(), SealedError> {
    StoreLock::take(secret.store_of(path))
        .map_err(Reason::Write)
        .and_then(|lock| write(&lock, path, secret, bytes))
        .map(|()| KEPT.opened(secret.store_of(path), secret))
        .map_err(|reason| SealedError::new(secret, reason))
}

impl StoreLock<'_> {
    /// [`seal_owner_only`] for a caller that holds the lock. The value is read back.
    pub(crate) fn seal(&self, secret: &Secret, bytes: &[u8]) -> Result<(), SealedError> {
        let path = secret.path_in(self.store());
        let kept = write(self, &path, secret, bytes).and_then(|()| open(&path, secret));
        let kept = kept.map_err(|reason| SealedError::new(secret, reason))?;
        if kept.is_none_or(|kept| kept.as_slice() != bytes) {
            return Err(SealedError::new(secret, Reason::Damaged));
        }
        KEPT.opened(self.store(), secret);
        Ok(())
    }
}

/// The value of `secret`, and whether this call made it with `mint`. Only a file that does not
/// exist is minted; two processes that mint at once end with the same value.
pub fn open_or_mint(
    store: &Path,
    secret: &Secret,
    mint: impl FnOnce() -> Zeroizing<Vec<u8>>,
) -> Result<(Zeroizing<Vec<u8>>, bool), SealedError> {
    let path = secret.path_in(store);
    if let Some(value) = open_sealed_at(&path, secret)? {
        return Ok((value, false));
    }
    mint_locked(&path, secret, mint).map_err(|reason| SealedError::new(secret, reason))
}

/// [`open_or_mint`] for a caller that has the path of the file and wants what `parse` reads in
/// the text of the value.
pub(crate) fn open_or_mint_text<T>(
    path: &Path,
    secret: &Secret,
    mint: impl FnOnce() -> Zeroizing<Vec<u8>>,
    parse: impl Fn(&str) -> Option<T>,
) -> Result<(T, bool), SealedError> {
    if let Some(value) = open_text(path, secret, &parse)? {
        return Ok((value, false));
    }
    let (value, minted) =
        mint_locked(path, secret, mint).map_err(|reason| SealedError::new(secret, reason))?;
    Ok((noted(path, secret, parse_text(&value, parse))?, minted))
}

fn mint_locked(
    path: &Path,
    secret: &Secret,
    mint: impl FnOnce() -> Zeroizing<Vec<u8>>,
) -> Result<(Zeroizing<Vec<u8>>, bool), Reason> {
    let lock = StoreLock::take(secret.store_of(path)).map_err(Reason::Write)?;
    // Another process can have minted while this one waited for the lock.
    if let Some(value) = open(path, secret)? {
        return Ok((value, false));
    }
    let value = mint();
    write(&lock, path, secret, &value)?;
    Ok((value, true))
}

/// What `parse` reads in the text of the file of `secret` at `path`; `None` only when the file
/// does not exist.
pub(crate) fn open_text<T>(
    path: &Path,
    secret: &Secret,
    parse: impl FnOnce(&str) -> Option<T>,
) -> Result<Option<T>, SealedError> {
    let read = open(path, secret)
        .and_then(|value| value.map(|value| parse_text(&value, parse)).transpose());
    noted(path, secret, read)
}

/// What `parse` reads in the text of `value`. A value that does not read is damaged, with no
/// more detail: the error of a parser could quote the secret.
fn parse_text<T>(value: &[u8], parse: impl FnOnce(&str) -> Option<T>) -> Result<T, Reason> {
    std::str::from_utf8(value)
        .ok()
        .and_then(parse)
        .ok_or(Reason::Damaged)
}

/// Runs what is left of the first sealing of `store`: the daemon calls it at each start, before
/// it reads a secret (ADR-0109 D6). A store key that cannot be used changes nothing.
/// `in_settings` names the secrets that a settings file unknown to this crate can hold.
pub fn first_sealing(store: &Path, in_settings: &[TokenInSettings]) -> FirstSealing {
    let mut places = vec![crate::telegram_state::token_in_settings()];
    places.extend_from_slice(in_settings);
    first::run(store, &first::Host::this(store, &places), &mut || {})
}

/// Keeps what the first sealing found of `store`, then opens each secret once, so the list of
/// the secrets that do not open is whole from the start. A later failure or repair changes it.
pub fn keep_standing(store: &Path, first: &FirstSealing) {
    KEPT.level_read(store, &first.level);
    for error in &first.closed {
        KEPT.failed(store, &error.secret, &error.reason);
    }
    let was_closed = |secret: &Secret| first.closed.iter().any(|error| error.secret == *secret);
    for secret in secret::every_listed_in(store) {
        // Its settings file can be the reason, and an open of its own file does not see that.
        if was_closed(&secret) {
            continue;
        }
        // The failure is kept by the open itself.
        drop(open_sealed(store, &secret));
    }
}

/// Whether the store key of `store` did not open because Windows gave no answer, which can
/// pass (ADR-0109, amendment of 2026-12-31).
pub(crate) fn waits_for_windows(store: &Path) -> bool {
    store_key::is_waiting(store)
}

/// Asks Windows again for the store key of `store`. Returns whether the wait is over: the key
/// opened, or failed for a reason that does not pass.
pub(crate) fn open_again(store: &Path) -> bool {
    store_key::open_again(store)
}

/// Whether the daemon token of `store` waits for its replacement (ADR-0109 D6).
pub(crate) fn token_waits(store: &Path) -> Result<bool, RecordError> {
    Ok(record::read(store)?.waits(Secret::DaemonToken.kind()))
}

/// Records that the daemon token of `store` was replaced. A store that is not sealed yet keeps
/// no record of it: its token is plain, so the first sealing asks for a replacement.
pub(crate) fn token_replaced(store: &Path) -> anyhow::Result<()> {
    let kind = Secret::DaemonToken.kind();
    let lock = StoreLock::take(store).map_err(anyhow::Error::msg)?;
    let record = record::read(store)?;
    if record.names(kind) {
        record
            .with_replaced(kind)
            .write(&lock)
            .map_err(anyhow::Error::msg)?;
    }
    Ok(())
}

/// Keeps in `store`, the one of a daemon in WSL, where the Windows daemon of `peer_store` writes
/// the path of its binary. The daemon calls it before the first sealing: each process that opens
/// the store key later finds the binary there. It does nothing outside WSL.
pub(crate) fn keep_windows_folder(store: &Path, peer_store: &Path) -> anyhow::Result<()> {
    mechanism::keep_folder(store, peer_store).context("keeping where Ralphy on Windows is")
}

/// Writes in `store`, the one of a daemon on Windows, that its binary is `binary`: a daemon in
/// WSL asks that binary to protect its store key.
pub(crate) fn offer_windows_binary(store: &Path, binary: &Path) -> anyhow::Result<()> {
    mechanism::write_path_file(store, binary).context("writing where Ralphy on Windows is")
}

/// The argument of the command that no help lists: a Ralphy in WSL runs it on Windows.
pub const SEAL_BYTES: &str = mechanism::SEAL_BYTES;

/// Reads one question of a Ralphy in WSL from `input` and writes only the answer to `output`.
/// It reads no settings and no store. Returns whether it did what it was asked.
pub fn seal_bytes(input: impl Read, output: impl Write) -> std::io::Result<bool> {
    mechanism::answer_one(input, output)
}

/// Opens the store key of `store`, or makes it when the store has none. Only the daemon calls
/// this (ADR-0109 D3). A store key that is gone after the first sealing is not made again.
pub fn ensure_store_key(store: &Path) -> Result<ProtectionLevel, StoreKeyError> {
    ensure_store_key_with(store, mechanism::order_for(store))
}

fn ensure_store_key_with(
    store: &Path,
    mechanisms: &[Mechanism],
) -> Result<ProtectionLevel, StoreKeyError> {
    let lock = StoreLock::take(store).map_err(StoreKeyError::Write)?;
    Ok(open_or_make_store_key(&lock, mechanisms)?
        .mechanism()
        .level())
}

fn open_or_make_store_key(
    lock: &StoreLock<'_>,
    mechanisms: &[Mechanism],
) -> Result<Arc<StoreKey>, StoreKeyError> {
    let store = lock.store();
    if let Some(key) = store_key::open(store)? {
        return Ok(key);
    }
    let record = record::read(store).map_err(StoreKeyError::Record)?;
    if record.names_any_kind() {
        return Err(StoreKeyError::Missing);
    }
    store_key::make(lock, mechanisms)
}

/// The protection level that the header of the store key names; `None` with no store key.
/// It does not open the store key.
pub fn protection_level(store: &Path) -> Result<Option<ProtectionLevel>, StoreKeyError> {
    Ok(store_key::named_mechanism(store)?.map(Mechanism::level))
}

fn open(path: &Path, secret: &Secret) -> Result<Option<Zeroizing<Vec<u8>>>, Reason> {
    open_after(path, secret, &mut || {})
}

/// [`open`], with `file_read` called between the read of the file and the read of its key: a
/// test ends a move up there. A reader takes no lock, so the key of the file it read can be gone;
/// the file then names the new key, and a second read finds both.
fn open_after(
    path: &Path,
    secret: &Secret,
    file_read: &mut dyn FnMut(),
) -> Result<Option<Zeroizing<Vec<u8>>>, Reason> {
    match open_once(path, secret, file_read) {
        Err(Reason::OtherStoreKey) => open_once(path, secret, file_read),
        read => read,
    }
}

fn open_once(
    path: &Path,
    secret: &Secret,
    file_read: &mut dyn FnMut(),
) -> Result<Option<Zeroizing<Vec<u8>>>, Reason> {
    let store = secret.store_of(path);
    // The record is read before the file: the first sealing writes them in the other order.
    let only_sealed = record::read(store)
        .map_err(Reason::Record)?
        .names(secret.kind());
    let Some(file) = read_if_present(path).map_err(Reason::Read)? else {
        return Ok(None);
    };
    if blob::is_sealed(&file) {
        file_read();
        let key = key_of(store, &file)?;
        return blob::open(&key, secret, &file).map(Some);
    }
    if only_sealed {
        return Err(Reason::Plain);
    }
    if has_no_value(&file) {
        return Err(Reason::Empty);
    }
    if !blob::can_be_plain(&file) {
        return Err(Reason::Damaged);
    }
    Ok(Some(file))
}

/// The key of `store` that the sealed `file` names. During a move up it is one of two. The new
/// one is looked for first: when its file is gone, the move ended, and the store key is the new
/// one. A store key that does not open is said before a damaged file: its repair can be enough.
fn key_of(store: &Path, file: &[u8]) -> Result<Arc<StoreKey>, Reason> {
    let named = blob::key_id(file);
    let next = match &named {
        Ok(id) => store_key::open_next_named(store, *id),
        Err(_) => Ok(None),
    };
    if let Ok(Some(key)) = next {
        return Ok(key);
    }
    let key = store_key::open(store)?.ok_or(StoreKeyError::Missing)?;
    if key.id() == named? {
        return Ok(key);
    }
    Err(next.map_or_else(Reason::NextStoreKey, |_| Reason::OtherStoreKey))
}

fn write(lock: &StoreLock<'_>, path: &Path, secret: &Secret, bytes: &[u8]) -> Result<(), Reason> {
    if has_no_value(bytes) {
        return Err(Reason::Empty);
    }
    let store = lock.store();
    let only_sealed = record::read(store)
        .map_err(Reason::Record)?
        .names(secret.kind());
    match store_key::open(store)? {
        Some(key) => write_file(path, &blob::seal(&key, secret, bytes)?),
        None if only_sealed => return Err(StoreKeyError::Missing.into()),
        None => write_file(path, bytes),
    }
    .map_err(Reason::Write)
}

/// Every secret is text, so a file that holds only a line end holds no value.
fn has_no_value(bytes: &[u8]) -> bool {
    bytes.trim_ascii().is_empty()
}

/// Writes `bytes` to `path` owner-only, in a folder it makes when there is none.
fn write_file(path: &Path, bytes: &[u8]) -> Result<(), String> {
    path.parent()
        .map_or(Ok(()), owner_only::create_owner_only_dir)
        .and_then(|()| owner_only::write_owner_only(path, bytes))
        .map_err(|e| format!("{e:#}"))
}

/// The bytes of the file `path`, erased when they are dropped.
pub(crate) fn read_plain(path: &Path) -> anyhow::Result<Zeroizing<Vec<u8>>> {
    std::fs::read(path)
        .map(Zeroizing::new)
        .with_context(|| format!("reading {}", path.display()))
}

/// The bytes of `path`; `None` only when it does not exist.
fn read_if_present(path: &Path) -> Result<Option<Zeroizing<Vec<u8>>>, String> {
    match std::fs::read(path) {
        Ok(bytes) => Ok(Some(Zeroizing::new(bytes))),
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => Ok(None),
        Err(e) => Err(format!("reading {}: {e}", path.display())),
    }
}

/// What is in `folder`; `None` only when it does not exist.
pub(crate) fn list_if_present(folder: &Path) -> anyhow::Result<Option<std::fs::ReadDir>> {
    match std::fs::read_dir(folder) {
        Ok(listing) => Ok(Some(listing)),
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => Ok(None),
        Err(e) => Err(e).with_context(|| format!("listing {}", folder.display())),
    }
}

/// Fills `buffer` from the random source of the operating system.
fn fill_random(buffer: &mut [u8]) -> Result<(), String> {
    getrandom::fill(buffer).map_err(|e| format!("the system gave no random bytes: {e}"))
}

/// The name of each sealed file; for a kind with an id, its last extension.
#[cfg(test)]
pub(crate) fn file_names() -> Vec<String> {
    let id = String::new;
    let of_an_id = [
        Secret::VaultIdentity { id: id() },
        Secret::PeerToken { id: id() },
        Secret::PeerKeyPassphrase { generation: id() },
    ];
    let name = |secret: Secret| {
        let path = secret.path_in(Path::new(""));
        Some(path.file_name()?.to_str()?.to_owned())
    };
    let extension = |name: String| Some(format!(".{}", name.rsplit_once('.')?.1));
    let whole = secret::ONE_PER_STORE.into_iter().filter_map(name);
    whole
        .chain(of_an_id.into_iter().filter_map(name).filter_map(extension))
        .collect()
}

#[cfg(test)]
mod tests;
