//! The record of the first sealing, `sealing.json`: which kinds of secret are sealed for good.

use std::collections::BTreeMap;
use std::path::Path;

/// The one version of the file that this code reads.
const VERSION: u32 = 1;

#[derive(Debug, serde::Deserialize)]
pub(super) struct Record {
    version: u32,
    /// The state of each kind. `sealed` is the only state, and a kind with any state is read
    /// as sealed, so an unknown one never lets a plain file in.
    secrets: BTreeMap<String, String>,
}

impl Record {
    /// Whether the secrets of `kind` are accepted only when they are sealed.
    pub(super) fn names(&self, kind: &str) -> bool {
        self.secrets.contains_key(kind)
    }

    pub(super) fn names_any_kind(&self) -> bool {
        !self.secrets.is_empty()
    }
}

/// The record of `store`; a store with no file has no kind sealed for good.
pub(super) fn read(store: &Path) -> Result<Record, String> {
    let path = store.join("sealing.json");
    let Some(bytes) = super::read_if_present(&path)? else {
        return Ok(Record {
            version: VERSION,
            secrets: BTreeMap::new(),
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
