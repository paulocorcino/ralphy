//! The generations of the peer key, and the pointer file that names the one in
//! use (ADR-0110 D2). A generation that the pointer does not name is not used.

use std::path::{Path, PathBuf};

use anyhow::{ensure, Context, Result};
use serde::de::DeserializeOwned;
use serde::{Deserialize, Serialize};

use crate::sealed::{self, Secret, StoreLock};

/// The name of the key file; a generation adds `.<generation>`.
pub(crate) const KEY_FILE: &str = "peer_ed25519";

const POINTER_FILE: &str = "peer-key.json";
const POINTER_VERSION: u32 = 1;

/// How many bytes of a path the prompt of `ssh` shows (OpenSSH 8.9, 9.5 and
/// 10.0, measured 2026-12-25). A cut path gets no answer (ADR-0110 D4).
const PROMPT_PATH_BYTES: usize = 100;

/// 8 random bytes in lowercase hex. It is part of a file name.
#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord)]
pub(super) struct Generation(String);

#[derive(Serialize, Deserialize)]
struct Pointer {
    version: u32,
    current: String,
}

/// Whether `id` can name a generation.
pub(crate) fn is_generation(id: &str) -> bool {
    id.len() == 16 && id.bytes().all(|b| matches!(b, b'0'..=b'9' | b'a'..=b'f'))
}

impl Generation {
    pub(super) fn random() -> Result<Generation> {
        let mut bytes = [0u8; 8];
        getrandom::fill(&mut bytes).context("the system gave no random bytes")?;
        Ok(Generation(crate::lower_hex(&bytes)))
    }

    /// The generation `id`, which the caller checked with [`is_generation`].
    pub(super) fn named(id: &str) -> Generation {
        Generation(id.to_owned())
    }

    pub(super) fn id(&self) -> &str {
        &self.0
    }

    pub(super) fn key_path(&self, store: &Path) -> PathBuf {
        folder(store).join(format!("{KEY_FILE}.{}", self.0))
    }

    /// The sealed secret that holds the passphrase of this generation.
    pub(super) fn passphrase(&self) -> Secret {
        Secret::PeerKeyPassphrase {
            generation: self.0.clone(),
        }
    }

    /// Deletes the files of this generation, all that it can.
    pub(super) fn remove(&self, lock: &StoreLock<'_>) -> Result<()> {
        let path = self.key_path(lock.store());
        let removed = [
            remove_file(&path),
            remove_file(&public_path(&path)),
            lock.remove(&self.passphrase()).map_err(Into::into),
        ];
        removed.into_iter().collect()
    }
}

/// The generations with a file in `store` that neither the pointer nor the record of
/// a replacement names.
pub(super) fn unnamed(store: &Path) -> Result<Vec<Generation>> {
    let mut found = with_a_file(store)?;
    if found.is_empty() {
        return Ok(found);
    }
    let named = [current(store)?, super::replacement::planned(store)?];
    found.retain(|one| !named.iter().flatten().any(|named| named == one));
    found.sort();
    found.dedup();
    Ok(found)
}

/// The generation of each key, public half and passphrase in `store`.
fn with_a_file(store: &Path) -> Result<Vec<Generation>> {
    let folder = folder(store);
    let mut ids = Vec::new();
    for item in sealed::list_if_present(&folder)?.into_iter().flatten() {
        let name = item
            .with_context(|| format!("listing {}", folder.display()))?
            .file_name();
        let id = name.to_str().and_then(of_key_file);
        ids.extend(id.map(|id| id.strip_suffix(".pub").unwrap_or(id).to_owned()));
    }
    for secret in sealed::peer_key_passphrases(store).map_err(anyhow::Error::msg)? {
        if let Secret::PeerKeyPassphrase { generation } = secret {
            ids.push(generation);
        }
    }
    ids.retain(|id| is_generation(id));
    Ok(ids.into_iter().map(Generation).collect())
}

/// Deletes `path`; a file that does not exist is deleted already.
pub(super) fn remove_file(path: &Path) -> Result<()> {
    match std::fs::remove_file(path) {
        Err(e) if e.kind() != std::io::ErrorKind::NotFound => {
            Err(e).with_context(|| format!("deleting {}", path.display()))
        }
        Ok(()) | Err(_) => Ok(()),
    }
}

/// Fails when `ssh` would cut the path of a new key file `path` in its prompt.
pub(super) fn ensure_ssh_can_name(path: &Path) -> Result<()> {
    let bytes = path.display().to_string().len();
    ensure!(
        bytes <= PROMPT_PATH_BYTES,
        "the path of the key file {} has {bytes} bytes. ssh shows only the first \
         {PROMPT_PATH_BYTES} when it asks for the passphrase, so Ralphy could not answer. \
         Use a shorter path for the Ralphy store",
        path.display()
    );
    Ok(())
}

pub(super) fn folder(store: &Path) -> PathBuf {
    store.join("ssh")
}

pub(super) fn pointer_path(store: &Path) -> PathBuf {
    folder(store).join(POINTER_FILE)
}

/// The public half of the key file `key`, where `ssh-keygen` writes it.
pub(super) fn public_path(key: &Path) -> PathBuf {
    let mut path = key.as_os_str().to_owned();
    path.push(".pub");
    PathBuf::from(path)
}

/// What the name of a key file has after `peer_ed25519.`.
pub(super) fn of_key_file(name: &str) -> Option<&str> {
    name.strip_prefix(KEY_FILE)?.strip_prefix('.')
}

/// The generation that the pointer of `store` names; `None` only when there is
/// no pointer file.
pub(super) fn current(store: &Path) -> Result<Option<Generation>> {
    let path = pointer_path(store);
    let pointer = read_naming(&path, POINTER_VERSION, |pointer: &Pointer| {
        (pointer.version, &pointer.current)
    })?;
    Ok(pointer.map(|pointer| Generation(pointer.current)))
}

/// The JSON file `path`, of the version `known`; `None` only when it does not exist.
/// `names` gives its version and the generation it names.
pub(super) fn read_naming<T: DeserializeOwned>(
    path: &Path,
    known: u32,
    names: impl Fn(&T) -> (u32, &String),
) -> Result<Option<T>> {
    let text = match std::fs::read_to_string(path) {
        Ok(text) => text,
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => return Ok(None),
        Err(e) => return Err(e).with_context(|| format!("reading {}", path.display())),
    };
    let file: T =
        serde_json::from_str(&text).with_context(|| format!("reading {}", path.display()))?;
    let (version, generation) = names(&file);
    ensure!(
        version == known,
        "{} has version {version}, which this version of Ralphy does not know: update Ralphy",
        path.display()
    );
    ensure!(
        is_generation(generation),
        "{} does not name a peer key",
        path.display()
    );
    Ok(Some(file))
}

/// Makes `generation` the one in use.
pub(super) fn point_at(store: &Path, generation: &Generation) -> Result<()> {
    let pointer = Pointer {
        version: POINTER_VERSION,
        current: generation.0.clone(),
    };
    let text = serde_json::to_vec(&pointer).context("writing the pointer of the peer key")?;
    crate::owner_only::write_owner_only(&pointer_path(store), &text)
}
