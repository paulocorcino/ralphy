//! Open without installing (ADR-0103 D12): a version of a cloud copy opened with its password
//! and held in memory only, so the operator restores single entries of it into any checkout
//! (ADR-0092 D15). It is never written to disk, and it is forgotten after [`OPENED_FOR`]
//! unused.

use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex, PoisonError};
use std::time::{Duration, Instant};

use ralphy_cloud_storage::{CloudStorage, StorageError};
use serde::Serialize;

use super::super::body::{Anchor, Body, EntryState};
use super::super::format::{self, VaultError};
use super::super::restore::{self, Confirmed, RestoreError, Restored};
use super::install::{registered_checkout, version_key};
use super::InstallError;

/// How long an opened copy stays in memory after its last use.
pub(crate) const OPENED_FOR: Duration = Duration::from_mins(15);

/// Why an open, a restore of an entry or a delete did nothing.
#[derive(Debug, thiserror::Error)]
pub(crate) enum CopyError {
    #[error("the copy or the version is not a cloud copy name")]
    BadName,
    #[error("this copy, version or entry is not there")]
    NotFound,
    #[error("the cloud copy is not open")]
    NotOpen,
    #[error("the cloud copy is not a vault")]
    NotAVault,
    #[error("wrong password")]
    WrongPassword,
    #[error("the project is not registered")]
    UnknownRepo,
    #[error("the entry cannot go to this checkout")]
    BadTarget,
    #[error(transparent)]
    Storage(#[from] StorageError),
    #[error("{0:#}")]
    Disk(anyhow::Error),
}

impl From<InstallError> for CopyError {
    fn from(e: InstallError) -> Self {
        match e {
            InstallError::UnknownRepo => CopyError::UnknownRepo,
            InstallError::BadName => CopyError::BadName,
            InstallError::NoSuchVersion => CopyError::NotFound,
            InstallError::NotAVault => CopyError::NotAVault,
            InstallError::Storage(e) => CopyError::Storage(e),
            InstallError::Disk(e) => CopyError::Disk(e),
            e @ InstallError::VaultThere => CopyError::Disk(anyhow::Error::new(e)),
        }
    }
}

/// One entry of an opened copy, as the vault list shows it; never its content.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub(crate) struct OpenedEntry {
    pub(crate) path: String,
    pub(crate) state: EntryState,
    pub(crate) last: Option<String>,
    pub(crate) size: Option<u64>,
}

/// What a restore of one entry did.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum EntryRestored {
    Written,
    /// A file is at the target and the operator has not confirmed the overwrite.
    AskOverwrite,
}

/// The content of one entry of an opened copy, as a checkout receives it.
pub(crate) struct EntryContent {
    /// The path of the entry in its checkout.
    pub(crate) path: String,
    pub(crate) content: Vec<u8>,
    pub(crate) executable: bool,
}

struct Held {
    body: Body,
    used: Instant,
}

/// The opened copies of this daemon, keyed `<copy>/<version>`.
#[derive(Clone, Default)]
pub(crate) struct OpenedCopies(Arc<Mutex<HashMap<String, Held>>>);

impl OpenedCopies {
    /// Opens `version` of `copy` with `password` and lists its entries; writes nothing.
    pub(crate) fn open(
        &self,
        storage: &dyn CloudStorage,
        (copy, version): (&str, &str),
        password: &str,
        now: Instant,
    ) -> Result<Vec<OpenedEntry>, CopyError> {
        let (space, key) = version_key(copy, version)?;
        if storage.stat(&space, &key)?.is_none() {
            return Err(CopyError::NotFound);
        }
        let bytes = storage.get(&space, &key)?;
        let body = format::open(&bytes, password)
            .map_err(|e| match e {
                VaultError::WrongPassword => CopyError::WrongPassword,
                VaultError::PasswordTooShort
                | VaultError::NotAVault
                | VaultError::Damaged(_)
                | VaultError::Undecryptable { .. }
                | VaultError::BodyNotValid { .. }
                | VaultError::NewerBody(_)
                | VaultError::Encrypt(_) => CopyError::NotAVault,
            })?
            .body;
        let entries = body.entries.iter().map(row).collect();
        let mut held = self.held(now);
        held.insert(format!("{copy}/{version}"), Held { body, used: now });
        Ok(entries)
    }

    /// Writes the current version of the entry `path` of an opened copy into `checkout`, over
    /// a file there only with `overwrite`.
    pub(crate) fn restore_entry(
        &self,
        checkout: &Path,
        (copy, version): (&str, &str),
        (path, overwrite): (&str, bool),
        now: Instant,
    ) -> Result<EntryRestored, CopyError> {
        let entry = self.entry_content((copy, version), path, now)?;
        write_entry(checkout, &entry, overwrite)
    }

    /// The current version of the entry `path` of an opened copy.
    pub(crate) fn entry_content(
        &self,
        (copy, version): (&str, &str),
        path: &str,
        now: Instant,
    ) -> Result<EntryContent, CopyError> {
        let mut held = self.held(now);
        let opened = held
            .get_mut(&format!("{copy}/{version}"))
            .ok_or(CopyError::NotOpen)?;
        opened.used = now;
        let entry = opened
            .body
            .entries
            .iter()
            .find(|e| e.path == path)
            .ok_or(CopyError::NotFound)?;
        // An entry outside the checkout names a path of the host that sent it.
        if entry.anchor != Anchor::Checkout {
            return Err(CopyError::BadTarget);
        }
        let version = entry.versions.last().ok_or(CopyError::NotFound)?;
        Ok(EntryContent {
            path: entry.path.clone(),
            content: version.content.clone(),
            executable: entry.executable,
        })
    }

    /// Forgets every opened version of `copy`.
    pub(crate) fn forget_copy(&self, copy: &str) {
        let prefix = format!("{copy}/");
        self.held(Instant::now())
            .retain(|key, _| !key.starts_with(&prefix));
    }

    /// The held copies, without those unused for [`OPENED_FOR`] at `now`.
    fn held(&self, now: Instant) -> std::sync::MutexGuard<'_, HashMap<String, Held>> {
        // A panic while the map was held leaves whole entries: none is half written.
        let mut held = self.0.lock().unwrap_or_else(PoisonError::into_inner);
        held.retain(|_, h| now.saturating_duration_since(h.used) < OPENED_FOR);
        held
    }
}

/// Writes `entry` into `checkout`, over a file there only with `overwrite`.
pub(crate) fn write_entry(
    checkout: &Path,
    entry: &EntryContent,
    overwrite: bool,
) -> Result<EntryRestored, CopyError> {
    let content = (entry.content.as_slice(), entry.executable);
    let said = Confirmed {
        restore: true,
        overwrite,
    };
    match restore::restore(checkout, &entry.path, content, said) {
        Ok(Restored::Written) => Ok(EntryRestored::Written),
        Ok(Restored::AskOverwrite(_)) => Ok(EntryRestored::AskOverwrite),
        Ok(Restored::AskFirst) | Err(RestoreError::BadTarget | RestoreError::Confined(_)) => {
            Err(CopyError::BadTarget)
        }
        Err(RestoreError::Disk(e)) => Err(CopyError::Disk(e)),
    }
}

/// The checkout of the registered project `repo`.
pub(crate) fn checkout_of(registry_path: &Path, repo: &str) -> Result<PathBuf, CopyError> {
    Ok(registered_checkout(registry_path, repo)?)
}

fn row(entry: &super::super::body::Entry) -> OpenedEntry {
    let last = entry.versions.last();
    OpenedEntry {
        path: entry.path.clone(),
        state: entry.state,
        last: last.map(|v| v.time.clone()),
        size: last.map(|v| v.size),
    }
}

#[cfg(test)]
mod tests;
