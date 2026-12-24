//! The store key file, `store-key`: `RALPHY-STORE-KEY 1 <mechanism>\n`, the id of the key
//! (8 bytes), then the bytes that the mechanism protects (ADR-0109 D4).

use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::sync::{Arc, LazyLock, Mutex, PoisonError};

use zeroize::Zeroizing;

use super::error::StoreKeyError;
use super::lock::StoreLock;
use super::mechanism::{self, Mechanism};

const HEADER: &[u8] = b"RALPHY-STORE-KEY 1 ";
const KEY_LEN: usize = 32;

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

/// A store key in memory, with the file it came from.
struct Opened {
    file: Zeroizing<Vec<u8>>,
    key: Arc<StoreKey>,
}

/// The keys this process opened, one per store: the mechanism runs once per key file.
static OPENED: LazyLock<Mutex<HashMap<PathBuf, Opened>>> = LazyLock::new(Mutex::default);

/// The store key of `store`, opened with the mechanism its header names and no other; `None`
/// when the store has none. The file is read on each call, so a key that is gone or replaced
/// is never used from memory to seal.
pub(super) fn open(store: &Path) -> Result<Option<Arc<StoreKey>>, StoreKeyError> {
    let Some(file) = read_file(store)? else {
        return Ok(None);
    };
    let mut opened = OPENED.lock().unwrap_or_else(PoisonError::into_inner);
    if let Some(known) = opened.get(store).filter(|known| known.file == file) {
        return Ok(Some(Arc::clone(&known.key)));
    }
    let key = Arc::new(open_file(&file)?);
    let entry = Opened {
        file,
        key: Arc::clone(&key),
    };
    opened.insert(store.to_path_buf(), entry);
    Ok(Some(key))
}

/// The mechanism that the header of the store key names; `None` with no store key.
pub(super) fn named_mechanism(store: &Path) -> Result<Option<Mechanism>, StoreKeyError> {
    let Some(file) = read_file(store)? else {
        return Ok(None);
    };
    Ok(Some(parse(&file)?.mechanism))
}

/// Makes the store key under the first of `mechanisms` that works, or owner-only when none
/// does. The file is opened in memory before it is written, so a key that does not open leaves no
/// file. The caller holds the lock and found no store key.
pub(super) fn make(
    lock: &StoreLock<'_>,
    mechanisms: &[Mechanism],
) -> Result<Arc<StoreKey>, StoreKeyError> {
    let mut id = KeyId::default();
    let mut bytes = Zeroizing::new([0u8; KEY_LEN]);
    super::fill_random(&mut id).map_err(StoreKeyError::Write)?;
    super::fill_random(bytes.as_mut_slice()).map_err(StoreKeyError::Write)?;

    let (mechanism, protected) = mechanism::protect_with_first(mechanisms, bytes.as_slice());
    let word = mechanism.word().as_bytes();
    let file = Zeroizing::new([HEADER, word, b"\n", &id, &protected].concat());
    let same = |key: &StoreKey| key.id == id && key.bytes == bytes;
    if !same(&open_file(&file)?) {
        return Err(StoreKeyError::Damaged);
    }
    super::write_file(&path_in(lock.store()), &file).map_err(StoreKeyError::Write)?;
    open(lock.store())?
        .filter(|key| same(key))
        .ok_or(StoreKeyError::Damaged)
}

fn path_in(store: &Path) -> PathBuf {
    store.join("store-key")
}

/// Whether `store` has no store key. One that cannot be looked at counts as present.
pub(super) fn is_absent(store: &Path) -> bool {
    matches!(path_in(store).try_exists(), Ok(false))
}

fn read_file(store: &Path) -> Result<Option<Zeroizing<Vec<u8>>>, StoreKeyError> {
    super::read_if_present(&path_in(store)).map_err(StoreKeyError::Read)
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
        .unprotect(parts.protected)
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
