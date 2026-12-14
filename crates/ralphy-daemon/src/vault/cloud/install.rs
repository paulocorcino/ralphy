//! Install: a version of a cloud copy written as the vault of a registered checkout
//! (ADR-0103 D12; ADR-0092 D3 as amended: a vault may move to another host by a restore).
//! A vault already there is kept beside it as `.ralphy.vault.bak-YYYYMMDD-HHMMSS` (UTC).

use std::io::Write;
use std::path::{Path, PathBuf};

use anyhow::Context;
use ralphy_cloud_storage::{CloudStorage, Key, Space, StorageError};

use super::super::capture::{replace, write_whole};
use super::super::keystore::KeyStore;
use super::super::locate::{checkout_root, LocateError};
use super::super::{format, FILE_NAME};
use super::{read_states, record, SendError, SendState, VaultSpace, VAULTS_SPACE};

/// Where an install wrote: the vault file, and the backup of the vault it replaced.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct Installed {
    pub(crate) installed: PathBuf,
    pub(crate) backup: Option<PathBuf>,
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
    let (space, key) = version_key(copy, version)?;
    let created = storage
        .stat(&space, &key)?
        .ok_or(InstallError::NoSuchVersion)?
        .created;
    let bytes = storage.get(&space, &key)?;
    if !format::has_header(&bytes) {
        return Err(InstallError::NotAVault);
    }
    let backup = keep_backup(checkout, now).map_err(InstallError::Disk)?;
    // The vault is replaced only while it still holds the bytes the backup took, so a write
    // that lands between the two steps fails the install instead of losing its version.
    match &backup {
        Some((_, old)) => replace(&checkout.join(FILE_NAME), old, &bytes),
        None => write_whole(checkout, &bytes),
    }
    .map_err(InstallError::Disk)?;
    forget_identity(checkout, store).map_err(InstallError::Disk)?;
    if let Ok(Some(id)) = format::vault_id(&bytes) {
        record_version(store, id, version, created)?;
    }
    Ok(Installed {
        installed: checkout.join(FILE_NAME),
        backup: backup.map(|(path, _)| path),
    })
}

/// Whether `name` may be one part of a cloud key: not empty, no separator, no leading dot.
pub(super) fn is_plain_name(name: &str) -> bool {
    !name.is_empty() && !name.contains(['/', '\\']) && !name.starts_with('.')
}

pub(super) fn version_key(copy: &str, version: &str) -> Result<(Space, Key), InstallError> {
    if !is_plain_name(copy)
        || !is_plain_name(version)
        || Path::new(version).extension().is_none_or(|e| e != "vault")
    {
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

/// The installed version becomes the parent of the next send of its vault id.
fn record_version(
    store: &Path,
    id: format::VaultId,
    version: &str,
    created: jiff::Timestamp,
) -> Result<(), InstallError> {
    let mut states = read_states(store);
    let space = VaultSpace {
        state: SendState::Sent,
        sent_at: Some(created.to_string()),
        last_version: Some(version.to_owned()),
        error: None,
    };
    record(store, &mut states, id, space).map_err(|e| match e {
        SendError::Disk(e) => InstallError::Disk(e),
        SendError::Body(e) => InstallError::Disk(anyhow::anyhow!("{e:?}")),
    })
}

#[cfg(test)]
mod tests;
