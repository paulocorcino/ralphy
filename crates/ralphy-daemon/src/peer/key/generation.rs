//! The generations of the peer key, and the pointer file that names the one in
//! use (ADR-0110 D2). A generation that the pointer does not name is not used.

use std::path::{Path, PathBuf};

use anyhow::{ensure, Context, Result};
use serde::{Deserialize, Serialize};

use crate::sealed::Secret;

/// The name of the key file; a generation adds `.<generation>`.
pub(crate) const KEY_FILE: &str = "peer_ed25519";

const POINTER_FILE: &str = "peer-key.json";
const POINTER_VERSION: u32 = 1;

/// 8 random bytes in lowercase hex. It is part of a file name.
#[derive(Debug, Clone, PartialEq, Eq)]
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

    pub(super) fn key_path(&self, store: &Path) -> PathBuf {
        folder(store).join(format!("{KEY_FILE}.{}", self.0))
    }

    /// The sealed secret that holds the passphrase of this generation.
    pub(super) fn passphrase(&self) -> Secret {
        Secret::PeerKeyPassphrase {
            generation: self.0.clone(),
        }
    }
}

pub(super) fn folder(store: &Path) -> PathBuf {
    store.join("ssh")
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
    let path = folder(store).join(POINTER_FILE);
    let text = match std::fs::read_to_string(&path) {
        Ok(text) => text,
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => return Ok(None),
        Err(e) => return Err(e).with_context(|| format!("reading {}", path.display())),
    };
    let pointer: Pointer =
        serde_json::from_str(&text).with_context(|| format!("reading {}", path.display()))?;
    ensure!(
        pointer.version == POINTER_VERSION,
        "{} has version {}, which this version of Ralphy does not know: update Ralphy",
        path.display(),
        pointer.version
    );
    ensure!(
        is_generation(&pointer.current),
        "{} does not name a peer key",
        path.display()
    );
    Ok(Some(Generation(pointer.current)))
}

/// Makes `generation` the one in use.
pub(super) fn point_at(store: &Path, generation: &Generation) -> Result<()> {
    let pointer = Pointer {
        version: POINTER_VERSION,
        current: generation.0.clone(),
    };
    let text = serde_json::to_vec(&pointer).context("writing the pointer of the peer key")?;
    crate::owner_only::write_owner_only(&folder(store).join(POINTER_FILE), &text)
}
