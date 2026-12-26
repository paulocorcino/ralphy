//! The record of the first sealing, `sealing.json`: which kinds of secret are sealed for good,
//! and which one-time steps are done.

use std::collections::BTreeMap;
use std::path::{Path, PathBuf};

use super::error::RecordError;
use super::lock::StoreLock;
use super::store_key;

/// The one version of the file that this code reads.
const VERSION: u32 = 1;

#[derive(Debug, Clone, serde::Serialize, serde::Deserialize)]
pub(super) struct Record {
    version: u32,
    /// The state of each kind. `sealed` is the only state, and a kind with any state is read
    /// as sealed, so an unknown one never lets a plain file in.
    secrets: BTreeMap<String, String>,
    /// The one-time steps that ran, and the kinds that were replaced.
    #[serde(default)]
    done: Vec<String>,
    /// The kinds that wait for their replacement.
    #[serde(default)]
    pending: Vec<String>,
}

impl Record {
    /// This record, with the secrets of `kind` sealed for good.
    pub(super) fn with_sealed(&self, kind: &str) -> Record {
        let mut record = self.clone();
        record.secrets.insert(kind.to_owned(), "sealed".to_owned());
        record
    }

    /// This record, with the one-time step `step` done.
    pub(super) fn with_done(&self, step: &str) -> Record {
        let mut record = self.clone();
        record.done.push(step.to_owned());
        record
    }

    /// This record, with the secret of `kind` waiting for its replacement.
    pub(super) fn with_waiting(&self, kind: &str) -> Record {
        let mut record = self.clone();
        if !record.pending.iter().any(|waiting| waiting == kind) {
            record.pending.push(kind.to_owned());
        }
        record
    }

    /// This record, with the secret of `kind` replaced.
    pub(super) fn with_replaced(&self, kind: &str) -> Record {
        let mut record = self.clone();
        record.pending.retain(|waiting| waiting != kind);
        if !record.is_done(kind) {
            record.done.push(kind.to_owned());
        }
        record
    }

    /// Whether the secret of `kind` waits for its replacement. A sealed kind that was never
    /// replaced waits too: an older version wrote no mark.
    pub(super) fn waits(&self, kind: &str) -> bool {
        self.pending.iter().any(|waiting| waiting == kind)
            || (self.names(kind) && !self.is_done(kind))
    }

    pub(super) fn is_done(&self, step: &str) -> bool {
        self.done.iter().any(|done| done == step)
    }

    /// Writes this record in the store of `lock`.
    pub(super) fn write(&self, lock: &StoreLock<'_>) -> Result<(), String> {
        let json = serde_json::to_vec(self).map_err(|e| format!("writing the record: {e}"))?;
        super::write_file(&path_in(lock.store()), &json)
    }

    /// Whether the secrets of `kind` are accepted only when they are sealed.
    pub(super) fn names(&self, kind: &str) -> bool {
        self.secrets.contains_key(kind)
    }

    pub(super) fn names_any_kind(&self) -> bool {
        !self.secrets.is_empty()
    }
}

fn path_in(store: &Path) -> PathBuf {
    store.join("sealing.json")
}

/// The record of `store`; a store with no file has no kind sealed for good.
pub(super) fn read(store: &Path) -> Result<Record, RecordError> {
    read_file(store).map_err(|why| RecordError {
        why,
        store_key_absent: store_key::is_absent(store),
    })
}

fn read_file(store: &Path) -> Result<Record, String> {
    let path = path_in(store);
    let Some(bytes) = super::read_if_present(&path)? else {
        return Ok(Record {
            version: VERSION,
            secrets: BTreeMap::new(),
            done: Vec::new(),
            pending: Vec::new(),
        });
    };
    let record: Record =
        serde_json::from_slice(&bytes).map_err(|e| format!("{}: {e}", path.display()))?;
    if record.version != VERSION {
        return Err(format!(
            "{} has a version that this version of Ralphy does not know",
            path.display()
        ));
    }
    Ok(record)
}
