//! The store key file, `store-key`: `RALPHY-STORE-KEY 1 <mechanism>\n`, the id of the key
//! (8 bytes), then the bytes that the mechanism protects (ADR-0109 D4). The file `store-key.next`
//! is the same for the key of a move up that did not end.

use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::sync::{Arc, LazyLock, Mutex, PoisonError};

use anyhow::Context;
use zeroize::Zeroizing;

use super::error::StoreKeyError;
use super::lock::StoreLock;
use super::mechanism::{self, Mechanism};
use super::sync::sync_folder;

const HEADER: &[u8] = b"RALPHY-STORE-KEY 1 ";
pub(super) const KEY_LEN: usize = 32;

/// The random name of one store key; each sealed file holds the id of its key.
pub(super) type KeyId = [u8; 8];

/// An opened store key.
pub(super) struct StoreKey {
    id: KeyId,
    mechanism: Mechanism,
    bytes: Zeroizing<[u8; KEY_LEN]>,
}

impl StoreKey {
    pub(super) fn id(&self) -> KeyId {
        self.id
    }

    pub(super) fn mechanism(&self) -> Mechanism {
        self.mechanism
    }

    pub(super) fn bytes(&self) -> &[u8; KEY_LEN] {
        &self.bytes
    }
}

/// What the opening of a store key file gave, with the file.
struct Opened {
    file: Zeroizing<Vec<u8>>,
    key: Result<Arc<StoreKey>, StoreKeyError>,
}

/// The keys this process opened, by the path of the key file. The mechanism runs once per key
/// file, also when it fails: each secret of the store waits for it, and a program that hangs
/// would hold each one up. A start of the daemon asks it again.
static OPENED: LazyLock<Mutex<HashMap<PathBuf, Opened>>> = LazyLock::new(Mutex::default);

/// The store key of `store`, opened with the mechanism its header names and no other; `None`
/// when the store has none. The file is read on each call, so a key that is gone or replaced
/// is never used from memory to seal.
pub(super) fn open(store: &Path) -> Result<Option<Arc<StoreKey>>, StoreKeyError> {
    open_at(path_in(store))
}

/// The key of a move up that did not end, or `None`.
pub(super) fn open_next(store: &Path) -> Result<Option<Arc<StoreKey>>, StoreKeyError> {
    open_at(next_path_in(store))
}

/// [`open_next`] when its key has the id `id`; another one is not opened.
pub(super) fn open_next_named(
    store: &Path,
    id: KeyId,
) -> Result<Option<Arc<StoreKey>>, StoreKeyError> {
    let path = next_path_in(store);
    match read_file(&path)? {
        Some(file) if parse(&file)?.id == id => open_read(path, file).map(Some),
        Some(_) | None => Ok(None),
    }
}

/// The id that the key of a move up has; `None` when its file does not say it.
pub(super) fn next_id(store: &Path) -> Result<Option<KeyId>, StoreKeyError> {
    let file = read_file(&next_path_in(store))?;
    Ok(file.and_then(|file| parts_of(&file).map(|parts| parts.id)))
}

fn open_at(path: PathBuf) -> Result<Option<Arc<StoreKey>>, StoreKeyError> {
    let file = read_file(&path)?;
    file.map(|file| open_read(path, file)).transpose()
}

/// The key of `file`, which was read at `path`.
fn open_read(path: PathBuf, file: Zeroizing<Vec<u8>>) -> Result<Arc<StoreKey>, StoreKeyError> {
    let mut opened = OPENED.lock().unwrap_or_else(PoisonError::into_inner);
    if let Some(known) = opened.get(&path).filter(|known| known.file == file) {
        return known.key.clone();
    }
    let key = open_file(&file).map(Arc::new);
    let entry = Opened {
        file,
        key: key.clone(),
    };
    opened.insert(path, entry);
    key
}

/// The mechanism that the header of the store key names; `None` with no store key.
pub(super) fn named_mechanism(store: &Path) -> Result<Option<Mechanism>, StoreKeyError> {
    let Some(file) = read_file(&path_in(store))? else {
        return Ok(None);
    };
    Ok(Some(parse(&file)?.mechanism))
}

/// A new store key that is not on disk. It opened once from the bytes of its file.
pub(super) struct NewKey {
    file: Zeroizing<Vec<u8>>,
    key: StoreKey,
    kept: Kept,
}

/// What a mechanism keeps of a new key outside its file. It is deleted when no file needs it.
struct Kept {
    mechanism: Mechanism,
    id: KeyId,
    in_a_file: bool,
}

impl Drop for Kept {
    fn drop(&mut self) {
        if !self.in_a_file {
            self.mechanism.forget_unused(self.id);
        }
    }
}

impl NewKey {
    /// A key under the first of `mechanisms` that works; `None` when none does. `in_use` is the
    /// mechanism of the key that it replaces.
    pub(super) fn under(
        mechanisms: &[Mechanism],
        in_use: Option<Mechanism>,
    ) -> Result<Option<NewKey>, StoreKeyError> {
        let mut id = KeyId::default();
        let mut bytes = Zeroizing::new([0u8; KEY_LEN]);
        super::fill_random(&mut id).map_err(StoreKeyError::Write)?;
        super::fill_random(bytes.as_mut_slice()).map_err(StoreKeyError::Write)?;
        let Some((mechanism, protected)) =
            mechanism::protect_with_first(mechanisms, in_use, bytes.as_slice(), id)
        else {
            return Ok(None);
        };
        let kept = Kept {
            mechanism,
            id,
            in_a_file: false,
        };
        let word = mechanism.word().as_bytes();
        let file = Zeroizing::new([HEADER, word, b"\n", &id, &protected].concat());
        let key = open_file(&file)?;
        if key.id != id || key.bytes != bytes {
            return Err(StoreKeyError::Damaged);
        }
        Ok(Some(NewKey { file, key, kept }))
    }

    pub(super) fn key(&self) -> &StoreKey {
        &self.key
    }

    /// Writes the file of the key at `path`, where no file is.
    pub(super) fn write(&mut self, path: &Path) -> Result<(), StoreKeyError> {
        let written = super::write_file(path, &self.file).map_err(StoreKeyError::Write);
        // A write that failed late can leave the file there.
        self.kept.in_a_file = written.is_ok() || can_be_there(path);
        written
    }

    /// Deletes the file at `path` that [`NewKey::write`] made and that does not open.
    pub(super) fn take_back(self, path: &Path) -> anyhow::Result<()> {
        delete_key(path, || self.kept.mechanism.forget(self.kept.id))
    }

    /// `read`, the key that the file on disk gave, when it is this one.
    pub(super) fn checked(
        &self,
        read: Option<Arc<StoreKey>>,
    ) -> Result<Arc<StoreKey>, StoreKeyError> {
        read.filter(|key| key.id == self.key.id && key.bytes == self.key.bytes)
            .ok_or(StoreKeyError::Damaged)
    }
}

/// Makes the store key under the first of `mechanisms` that works, or owner-only when none
/// does. The caller holds the lock and found no store key.
pub(super) fn make(
    lock: &StoreLock<'_>,
    mechanisms: &[Mechanism],
) -> Result<Arc<StoreKey>, StoreKeyError> {
    let mut new = match NewKey::under(mechanisms, None)? {
        Some(new) => new,
        None => NewKey::under(&[Mechanism::OwnerOnly], None)?.ok_or(StoreKeyError::Damaged)?,
    };
    new.write(&path_in(lock.store()))?;
    let key = new.checked(open(lock.store())?)?;
    // A sealed file must not reach the disk before its key does.
    sync_folder(lock.store()).map_err(|e| StoreKeyError::Write(format!("{e:#}")))?;
    Ok(key)
}

/// Deletes the key of a move up, which does not open.
pub(super) fn drop_next(store: &Path) -> anyhow::Result<()> {
    let path = next_path_in(store);
    delete_key(&path, || forget_key_of(&path))
}

/// Deletes the key file `path` after `forget`, which deletes what the system keeps of the key. A
/// stop between the two leaves a file that does not open, and the next start deletes it.
fn delete_key(path: &Path, forget: impl FnOnce() -> Result<(), String>) -> anyhow::Result<()> {
    forget().map_err(|e| anyhow::anyhow!("deleting the store key from the system: {e}"))?;
    std::fs::remove_file(path).with_context(|| format!("deleting {}", path.display()))
}

/// Deletes what the system keeps of the keys of `store`, the one of a move up too.
pub(super) fn forget(store: &Path) -> anyhow::Result<()> {
    // The other systems keep nothing, so a file that does not read is no failure there.
    if !cfg!(any(target_os = "macos", test)) {
        return Ok(());
    }
    let refused: Vec<String> = [path_in(store), next_path_in(store)]
        .iter()
        .filter_map(|path| forget_key_of(path).err())
        .collect();
    anyhow::ensure!(refused.is_empty(), "{}", refused.join("; "));
    Ok(())
}

/// A file that does not say its mechanism and its id names nothing to delete.
fn forget_key_of(path: &Path) -> Result<(), String> {
    let file = super::read_if_present(path)?;
    let parts = file.as_deref().and_then(|file| parts_of(file));
    parts.map_or(Ok(()), |parts| parts.mechanism.forget(parts.id))
}

pub(super) fn path_in(store: &Path) -> PathBuf {
    store.join("store-key")
}

pub(super) fn next_path_in(store: &Path) -> PathBuf {
    store.join("store-key.next")
}

/// Whether `store` has no store key. One that cannot be looked at counts as present.
pub(super) fn is_absent(store: &Path) -> bool {
    matches!(path_in(store).try_exists(), Ok(false))
}

/// Whether a file can be at `path`: only a clear no is a no. Linux and macOS say
/// `NotADirectory` for a path through a file, and Windows says `NotFound`.
fn can_be_there(path: &Path) -> bool {
    use std::io::ErrorKind::{NotADirectory, NotFound};
    let found = std::fs::symlink_metadata(path);
    !found.is_err_and(|e| matches!(e.kind(), NotFound | NotADirectory))
}

fn read_file(path: &Path) -> Result<Option<Zeroizing<Vec<u8>>>, StoreKeyError> {
    super::read_if_present(path).map_err(StoreKeyError::Read)
}

/// The parts of a store key file.
struct Parts<'a> {
    mechanism: Mechanism,
    id: KeyId,
    protected: &'a [u8],
}

fn parse(file: &[u8]) -> Result<Parts<'_>, StoreKeyError> {
    parts_of(file).ok_or(StoreKeyError::Damaged)
}

fn parts_of(file: &[u8]) -> Option<Parts<'_>> {
    let rest = file.strip_prefix(HEADER)?;
    let end = rest.iter().position(|byte| *byte == b'\n')?;
    let mechanism = Mechanism::from_word(rest.get(..end)?)?;
    let (id, protected) = rest.get(end + 1..)?.split_first_chunk()?;
    Some(Parts {
        mechanism,
        id: *id,
        protected,
    })
}

fn open_file(file: &[u8]) -> Result<StoreKey, StoreKeyError> {
    let parts = parse(file)?;
    let plain = parts
        .mechanism
        .unprotect(parts.protected, parts.id)
        .map_err(StoreKeyError::Mechanism)?;
    let mut bytes = Zeroizing::new([0u8; KEY_LEN]);
    if plain.len() != KEY_LEN {
        return Err(StoreKeyError::Damaged);
    }
    bytes.copy_from_slice(&plain);
    Ok(StoreKey {
        id: parts.id,
        mechanism: parts.mechanism,
        bytes,
    })
}
