//! The store key file, `store-key`: `RALPHY-STORE-KEY 1 <mechanism>\n`, the id of the key
//! (8 bytes), then the bytes that the mechanism protects (ADR-0109 D4). The file `store-key.next`
//! is the same for the key of a move up that did not end.

use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::sync::{Arc, LazyLock, Mutex, PoisonError};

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
/// would hold each one up. [`open_again`] and a start of the daemon ask it again.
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
    let store = path.parent().unwrap_or(Path::new(""));
    let key = open_file(store, &file).map(Arc::new);
    let entry = Opened {
        file,
        key: key.clone(),
    };
    opened.insert(path, entry);
    key
}

/// The key files of `store` that did not open for a reason that can pass, with what they hold.
fn waiting(store: &Path) -> Vec<(PathBuf, Zeroizing<Vec<u8>>)> {
    let opened = OPENED.lock().unwrap_or_else(PoisonError::into_inner);
    [path_in(store), next_path_in(store)]
        .into_iter()
        .filter_map(|path| {
            let known = opened.get(&path)?;
            let can_pass = known.key.as_ref().is_err_and(StoreKeyError::can_pass);
            can_pass.then(|| (path, known.file.clone()))
        })
        .collect()
}

/// Whether a key of `store` did not open for a reason that can pass.
pub(super) fn is_waiting(store: &Path) -> bool {
    !waiting(store).is_empty()
}

/// Asks the mechanism again for each key of `store` that waits. Returns whether none waits any
/// more: each one opened, or failed for good. The keys in memory stay free while it asks, so no
/// other read waits for it.
pub(super) fn open_again(store: &Path) -> bool {
    for (path, file) in waiting(store) {
        let key = open_file(store, &file).map(Arc::new);
        if key.as_ref().is_err_and(StoreKeyError::can_pass) {
            return false;
        }
        let mut opened = OPENED.lock().unwrap_or_else(PoisonError::into_inner);
        opened.insert(path, Opened { file, key });
    }
    true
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
}

impl NewKey {
    /// A key for `store` under the first of `mechanisms` that works; `None` when none does.
    /// `in_use` is the mechanism of the key that it replaces.
    pub(super) fn under(
        store: &Path,
        mechanisms: &[Mechanism],
        in_use: Option<Mechanism>,
    ) -> Result<Option<NewKey>, StoreKeyError> {
        let mut id = KeyId::default();
        let mut bytes = Zeroizing::new([0u8; KEY_LEN]);
        super::fill_random(&mut id).map_err(StoreKeyError::Write)?;
        super::fill_random(bytes.as_mut_slice()).map_err(StoreKeyError::Write)?;
        let Some((mechanism, protected)) =
            mechanism::protect_with_first(store, mechanisms, in_use, bytes.as_slice())
        else {
            return Ok(None);
        };
        let word = mechanism.word().as_bytes();
        let file = Zeroizing::new([HEADER, word, b"\n", &id, &protected].concat());
        let key = open_file(store, &file)?;
        if key.id != id || key.bytes != bytes {
            return Err(StoreKeyError::Damaged);
        }
        Ok(Some(NewKey { file, key }))
    }

    pub(super) fn key(&self) -> &StoreKey {
        &self.key
    }

    pub(super) fn write(&self, path: &Path) -> Result<(), StoreKeyError> {
        super::write_file(path, &self.file).map_err(StoreKeyError::Write)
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
    let new = match NewKey::under(lock.store(), mechanisms, None)? {
        Some(new) => new,
        None => NewKey::under(lock.store(), &[Mechanism::OwnerOnly], None)?
            .ok_or(StoreKeyError::Damaged)?,
    };
    new.write(&path_in(lock.store()))?;
    let key = new.checked(open(lock.store())?)?;
    // A sealed file must not reach the disk before its key does.
    sync_folder(lock.store()).map_err(|e| StoreKeyError::Write(format!("{e:#}")))?;
    Ok(key)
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

/// The key that `file`, a store key file of `store`, holds.
fn open_file(store: &Path, file: &[u8]) -> Result<StoreKey, StoreKeyError> {
    let parts = parse(file)?;
    let plain = parts.mechanism.unprotect(store, parts.protected)?;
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
