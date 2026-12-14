//! The list of every cloud copy of the account: the objects of the vault space grouped by
//! copy, each with the label of its `meta.json` and its versions (ADR-0103 D4, D12).

use std::collections::{BTreeMap, BTreeSet};

use ralphy_cloud_storage::{CloudStorage, Object, Space, StorageError};
use serde::{Deserialize, Serialize};

use super::VAULTS_SPACE;

/// One cloud copy, as `GET /api/cloud-storage/copies` answers it.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub(crate) struct CloudCopy {
    pub(crate) copy: String,
    pub(crate) label: CopyLabel,
    pub(crate) origin_host: String,
    pub(crate) created: String,
    /// Newest first.
    pub(crate) versions: Vec<CopyVersion>,
}

/// The label of `meta.json`: the folder and the origin of the checkout that sent it first.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub(crate) struct CopyLabel {
    #[serde(default)]
    pub(crate) folder: String,
    #[serde(default)]
    pub(crate) remote: Option<String>,
}

/// One version of a cloud copy. `head` is true when no other version names it as its parent.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub(crate) struct CopyVersion {
    pub(crate) version: String,
    pub(crate) host: String,
    pub(crate) created: String,
    pub(crate) size: u64,
    pub(crate) head: bool,
}

#[derive(Debug, Default, Deserialize)]
struct MetaJson {
    #[serde(default)]
    label: CopyLabel,
    #[serde(default)]
    origin_host: String,
    #[serde(default)]
    created: String,
}

/// The objects of one copy, as the list of the space gives them.
#[derive(Default)]
struct Objects {
    metas: Vec<Object>,
    versions: Vec<(String, Object)>,
}

/// Every cloud copy of the vault space, sorted by copy id.
pub(crate) fn list(storage: &dyn CloudStorage) -> Result<Vec<CloudCopy>, StorageError> {
    let space = Space::new(VAULTS_SPACE)?;
    let mut by_copy: BTreeMap<String, Objects> = BTreeMap::new();
    for object in storage.list(&space, "")? {
        let mut parts = object.key.as_str().splitn(3, '/');
        let (Some(copy), Some(kind)) = (parts.next(), parts.next()) else {
            continue;
        };
        let entry = by_copy.entry(copy.to_owned()).or_default();
        match (kind, parts.next()) {
            ("meta.json", None) => entry.metas.push(object),
            ("versions", Some(name)) => entry.versions.push((name.to_owned(), object)),
            _ => {}
        }
    }
    by_copy
        .into_iter()
        .filter(|(_, objects)| !objects.versions.is_empty())
        .map(|(copy, objects)| one_copy(storage, &space, copy, objects))
        .collect()
}

fn one_copy(
    storage: &dyn CloudStorage,
    space: &Space,
    copy: String,
    objects: Objects,
) -> Result<CloudCopy, StorageError> {
    let meta = oldest_meta(storage, space, &objects.metas)?;
    Ok(CloudCopy {
        copy,
        label: meta.label,
        origin_host: meta.origin_host,
        created: meta.created,
        versions: versions(objects.versions),
    })
}

/// The oldest `meta.json` of a copy: two hosts may each write one before they see the other.
fn oldest_meta(
    storage: &dyn CloudStorage,
    space: &Space,
    metas: &[Object],
) -> Result<MetaJson, StorageError> {
    let Some(oldest) = metas.iter().min_by_key(|o| o.created) else {
        return Ok(MetaJson::default());
    };
    let bytes = storage.get(space, &oldest.key)?;
    Ok(serde_json::from_slice(&bytes).unwrap_or_else(|e| {
        tracing::warn!(error = %e, key = %oldest.key, "a meta.json is unreadable");
        MetaJson::default()
    }))
}

/// The versions newest first: a version name starts with its UTC time.
fn versions(mut objects: Vec<(String, Object)>) -> Vec<CopyVersion> {
    let parents: BTreeSet<String> = objects
        .iter()
        .filter_map(|(_, o)| o.meta.get("parent").map(str::to_owned))
        .collect();
    objects.sort_by(|(a, _), (b, _)| b.cmp(a));
    objects
        .into_iter()
        .map(|(name, object)| CopyVersion {
            head: !parents.contains(&name),
            host: object.meta.get("host").unwrap_or_default().to_owned(),
            created: object.created.to_string(),
            size: object.size,
            version: name,
        })
        .collect()
}
