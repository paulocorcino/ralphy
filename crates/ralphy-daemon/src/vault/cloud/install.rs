//! Install: a version of a cloud copy written as the vault of a registered checkout
//! (ADR-0103 D12; ADR-0092 D3 as amended: a vault may move to another host by a restore).
//! A vault already there is kept beside it as `.ralphy.vault.bak-YYYYMMDD-HHMMSS` (UTC).

use std::io::Write;
use std::path::{Path, PathBuf};

use anyhow::Context;
use ralphy_cloud_storage::{CloudStorage, Key, Space, StorageError};

use super::super::capture::{write_first, write_over, write_whole};
use super::super::keystore::KeyStore;
use super::super::locate::{checkout_root, LocateError};
use super::super::verbs::Written;
use super::super::{format, FILE_NAME};
use super::state::{hash_of, record_sent, Sent};
use super::VAULTS_SPACE;

/// Where an install wrote: the vault file, and the backup of the vault it replaced.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct Installed {
    pub(crate) installed: PathBuf,
    pub(crate) backup: Option<PathBuf>,
}

/// Whether an install may replace a vault it finds in the checkout.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Existing {
    /// A vault there is kept as a dated backup and replaced.
    Replace,
    /// A vault there fails the install, even one that appeared after the caller looked.
    Refuse,
}

/// Why an install wrote nothing.
#[derive(Debug, thiserror::Error)]
pub(crate) enum InstallError {
    #[error("the project is not registered")]
    UnknownRepo,
    #[error("the copy or the version is not a cloud copy name")]
    BadName,
    #[error("this version is not in the cloud")]
    NoSuchVersion,
    #[error("the cloud copy is not a vault")]
    NotAVault,
    #[error("a vault is already in the checkout")]
    VaultThere,
    #[error(transparent)]
    Storage(#[from] StorageError),
    #[error("{0:#}")]
    Disk(anyhow::Error),
}

/// Installs `version` of the cloud copy `copy` into the registered checkout of `repo`.
pub(crate) fn install_into(
    storage: &dyn CloudStorage,
    (registry_path, store): (&Path, &Path),
    repo: &str,
    (copy, version): (&str, &str),
    now: jiff::Timestamp,
) -> Result<Installed, InstallError> {
    let checkout = registered_checkout(registry_path, repo)?;
    install(storage, &checkout, store, (copy, version), now)
}

/// The checkout of the registered project `repo`.
pub(super) fn registered_checkout(
    registry_path: &Path,
    repo: &str,
) -> Result<PathBuf, InstallError> {
    checkout_root(registry_path, repo, &serde_json::json!({})).map_err(|e| match e {
        LocateError::Registry => InstallError::Disk(anyhow::anyhow!("{e}")),
        LocateError::UnknownRepo
        | LocateError::UnknownCheckout(_)
        | LocateError::OutsideProjects => InstallError::UnknownRepo,
    })
}

/// Installs `version` of `copy` into `checkout`; the daemon store `store` forgets the kept
/// identity of the checkout and records the version as the parent of the next send.
pub(super) fn install(
    storage: &dyn CloudStorage,
    checkout: &Path,
    store: &Path,
    (copy, version): (&str, &str),
    now: jiff::Timestamp,
) -> Result<Installed, InstallError> {
    let (created, bytes) = version_bytes(storage, copy, version)?;
    let given = GivenVersion {
        version,
        created,
        bytes: &bytes,
    };
    install_bytes(checkout, store, &given, Existing::Replace, now)
}

/// A version of a cloud copy given as bytes: its name, when it was made, and the vault.
pub(crate) struct GivenVersion<'a> {
    pub(crate) version: &'a str,
    pub(crate) created: jiff::Timestamp,
    pub(crate) bytes: &'a [u8],
}

/// When `version` of `copy` was made, and its bytes, which hold a vault.
pub(crate) fn version_bytes(
    storage: &dyn CloudStorage,
    copy: &str,
    version: &str,
) -> Result<(jiff::Timestamp, Vec<u8>), InstallError> {
    let (space, key) = version_key(copy, version)?;
    let created = storage
        .stat(&space, &key)?
        .ok_or(InstallError::NoSuchVersion)?
        .created;
    let bytes = storage.get(&space, &key)?;
    if !format::has_header(&bytes) {
        return Err(InstallError::NotAVault);
    }
    Ok((created, bytes))
}

/// Installs the given version into `checkout`, as [`install`] does with a version it reads.
pub(crate) fn install_bytes(
    checkout: &Path,
    store: &Path,
    given: &GivenVersion<'_>,
    existing: Existing,
    now: jiff::Timestamp,
) -> Result<Installed, InstallError> {
    let bytes = given.bytes;
    if !is_version_name(given.version) {
        return Err(InstallError::BadName);
    }
    if !format::has_header(bytes) {
        return Err(InstallError::NotAVault);
    }
    let keys = KeyStore::in_store(store);
    let backup = write_vault(checkout, &keys, bytes, existing, now)?;
    forget_identity(checkout, store).map_err(InstallError::Disk)?;
    if let Ok(Some(id)) = format::vault_id(bytes) {
        let hash = hash_of(bytes);
        let sent = Sent {
            version: given.version,
            at: given.created,
            hash: &hash,
        };
        record_sent(store, checkout, id, &sent).map_err(InstallError::Disk)?;
    }
    Ok(Installed {
        installed: checkout.join(FILE_NAME),
        backup: backup.map(|(path, _)| path),
    })
}

/// Writes `bytes` as the vault of `checkout`; the answer is the backup of the vault it
/// replaced and the bytes that backup holds.
fn write_vault(
    checkout: &Path,
    keys: &KeyStore,
    bytes: &[u8],
    existing: Existing,
    now: jiff::Timestamp,
) -> Result<Option<(PathBuf, Vec<u8>)>, InstallError> {
    if existing == Existing::Refuse {
        return match write_first(checkout, keys, bytes).map_err(InstallError::Disk)? {
            Written::New => Ok(None),
            Written::AlreadyThere => Err(InstallError::VaultThere),
        };
    }
    let backup = keep_backup(checkout, now).map_err(InstallError::Disk)?;
    // The vault is replaced only while it still holds the bytes the backup took, so a write
    // that lands between the two steps fails the install instead of losing its version.
    match &backup {
        Some((_, old)) => write_over(checkout, keys, old, bytes),
        None => write_whole(checkout, keys, bytes),
    }
    .map_err(InstallError::Disk)?;
    Ok(backup)
}

/// Whether `name` may be one part of a cloud key: not empty, no separator, no leading dot.
pub(super) fn is_plain_name(name: &str) -> bool {
    !name.is_empty() && !name.contains(['/', '\\']) && !name.starts_with('.')
}

/// Whether `name` may be the name of a version of a cloud copy.
pub(super) fn is_version_name(name: &str) -> bool {
    is_plain_name(name) && Path::new(name).extension().is_some_and(|e| e == "vault")
}

pub(super) fn version_key(copy: &str, version: &str) -> Result<(Space, Key), InstallError> {
    if !is_plain_name(copy) || !is_version_name(version) {
        return Err(InstallError::BadName);
    }
    let key = Key::new(&format!("{copy}/versions/{version}"))
        .map_err(|_not_a_key| InstallError::BadName)?;
    Ok((Space::new(VAULTS_SPACE)?, key))
}

/// Copies the vault of `checkout`, when it has one, to a new dated file beside it; a file of
/// that name is never replaced. Returns the backup and the bytes it holds.
fn keep_backup(
    checkout: &Path,
    now: jiff::Timestamp,
) -> anyhow::Result<Option<(PathBuf, Vec<u8>)>> {
    let vault = checkout.join(FILE_NAME);
    let old = match std::fs::read(&vault) {
        Ok(old) => old,
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => return Ok(None),
        Err(e) => return Err(e).with_context(|| format!("reading {}", vault.display())),
    };
    let name = format!("{FILE_NAME}.bak-{}", now.strftime("%Y%m%d-%H%M%S"));
    let backup = checkout.join(name);
    std::fs::File::create_new(&backup)
        .and_then(|mut file| file.write_all(&old).and_then(|()| file.sync_all()))
        .with_context(|| format!("writing {}", backup.display()))?;
    Ok(Some((backup, old)))
}

/// The identity kept for the checkout opens the vault that was there, not the installed one:
/// the next use asks the password of the installed vault.
fn forget_identity(checkout: &Path, store: &Path) -> anyhow::Result<()> {
    let keys = KeyStore::in_store(store);
    let kept = keys.identity_path(checkout)?;
    match std::fs::remove_file(&kept) {
        Err(e) if e.kind() != std::io::ErrorKind::NotFound => {
            Err(e).with_context(|| format!("deleting {}", kept.display()))
        }
        Ok(()) | Err(_) => keys.forget_old(checkout),
    }
}

#[cfg(test)]
mod tests;
