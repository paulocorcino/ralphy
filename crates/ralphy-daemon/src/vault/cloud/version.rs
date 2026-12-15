//! The write of one version of a cloud copy: `meta.json` when the copy has none, then the
//! version `<utc>-<host>-<random>.vault` with its host and parent (ADR-0103 D9, D11).

use std::collections::BTreeMap;
use std::path::Path;

use ralphy_cloud_storage::{CloudStorage, Key, Meta, Space, StorageError};
use serde_json::json;

use super::super::format::VaultId;
use super::VAULTS_SPACE;

/// What `meta.json` says about the vault, and the host that sends it.
pub(super) struct Label {
    folder: String,
    remote: Option<String>,
    host: String,
    now: jiff::Timestamp,
}

impl Label {
    /// The label of a vault in the folder named `folder`, sent by `host` at `now`.
    pub(in crate::vault) fn new(
        folder: String,
        remote: Option<String>,
        host: &str,
        now: jiff::Timestamp,
    ) -> Label {
        Label {
            folder,
            remote,
            host: host.to_owned(),
            now,
        }
    }

    /// The label of the vault of `checkout`, a folder of this host.
    pub(super) fn of(checkout: &Path, host: &str, now: jiff::Timestamp) -> Label {
        let folder = checkout
            .file_name()
            .map(|n| n.to_string_lossy().into_owned());
        let remote = ralphy_git_read::origin_url(checkout).map(|url| without_credentials(&url));
        Label::new(folder.unwrap_or_default(), remote, host, now)
    }

    fn meta_json(&self) -> Result<Vec<u8>, StorageError> {
        let meta = json!({
            "version": 1,
            "label": { "folder": self.folder, "remote": self.remote },
            "origin_host": self.host,
            "created": self.now.to_string(),
        });
        serde_json::to_vec(&meta).map_err(|e| StorageError::BadAnswer(e.to_string()))
    }
}

/// `url` with the user and password of its authority removed: `meta.json` leaves the host in
/// plain text, and an origin such as `https://user:token@host/repo` holds a credential.
pub(super) fn without_credentials(url: &str) -> String {
    let Some((scheme, rest)) = url.split_once("://") else {
        return url.to_owned();
    };
    let (authority, path) = rest
        .split_once('/')
        .map_or((rest, None), |(a, p)| (a, Some(p)));
    let Some((_, host)) = authority.rsplit_once('@') else {
        return url.to_owned();
    };
    match path {
        Some(path) => format!("{scheme}://{host}/{path}"),
        None => format!("{scheme}://{host}"),
    }
}

/// One send of the vault space: `meta.json` when it has none, the version of `bytes` with
/// `parent`, then the rotation. It records nothing in a daemon store. Returns the file name of
/// the version.
pub(in crate::vault) fn send_bytes(
    storage: &dyn CloudStorage,
    id: VaultId,
    bytes: &[u8],
    label: &Label,
    parent: Option<&str>,
) -> Result<String, StorageError> {
    let name = send_version(storage, id, bytes, label, parent)?;
    super::history::rotate(storage, id);
    Ok(name)
}

/// Writes `meta.json` when the vault space has none, then the new version. Returns the file
/// name of the version.
fn send_version(
    storage: &dyn CloudStorage,
    id: VaultId,
    bytes: &[u8],
    label: &Label,
    parent: Option<&str>,
) -> Result<String, StorageError> {
    let space = Space::new(VAULTS_SPACE)?;
    let meta_key = Key::new(&format!("{id}/meta.json"))?;
    if storage.stat(&space, &meta_key)?.is_none() {
        storage.create(&space, &meta_key, &label.meta_json()?, &Meta::default())?;
    }
    let key = Key::version(&id.to_string(), label.now, &label.host, random())?;
    let name = key
        .as_str()
        .rsplit('/')
        .next()
        .unwrap_or_default()
        .to_owned();
    let host = key_host(&name);
    let pairs = BTreeMap::from([
        ("host".to_owned(), host),
        ("parent".to_owned(), parent.unwrap_or_default().to_owned()),
    ]);
    storage.create(&space, &key, bytes, &Meta::new(pairs)?)?;
    Ok(name)
}

/// The `<host>` part of a version file name `<utc>-<host>-<random>.vault`.
fn key_host(name: &str) -> String {
    let stem = name.strip_suffix(".vault").unwrap_or(name);
    let without_random = stem.rsplit_once('-').map_or(stem, |(rest, _)| rest);
    let host = without_random.split_once('-').map_or("", |(_, host)| host);
    host.to_owned()
}

fn random() -> u32 {
    let [a, b, c, d, ..] = uuid::Uuid::new_v4().into_bytes();
    u32::from_be_bytes([a, b, c, d])
}

#[cfg(test)]
mod tests;
