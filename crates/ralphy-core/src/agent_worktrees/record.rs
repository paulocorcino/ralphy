//! The origin record `.ralphy/agent-worktrees.json` of the primary (ADR-0100
//! D5): the origins open now, each with the trees and branches it found when
//! it opened, and the origins of each tree an origin created. Git's own list
//! stays the only list of trees (D2): the record holds origin only.

use std::collections::BTreeMap;
use std::io::Write as _;
use std::path::{Path, PathBuf};

use anyhow::{Context, Result};
use serde::{Deserialize, Serialize};

use super::Origin;

/// The schema version this module reads and writes.
const VERSION: u32 = 1;

/// The whole record, as it is on disk.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub(crate) struct Record {
    pub(crate) version: u32,
    /// Origin id (`run:<id>`, `console:<id>`) → what it found when it opened.
    #[serde(default)]
    pub(crate) open: BTreeMap<String, OpenOrigin>,
    /// Tree path in git's spelling → the origins that created it.
    #[serde(default)]
    pub(crate) trees: BTreeMap<String, Vec<Origin>>,
}

impl Default for Record {
    fn default() -> Self {
        Self {
            version: VERSION,
            open: BTreeMap::new(),
            trees: BTreeMap::new(),
        }
    }
}

/// An origin that has opened and not closed yet.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub(crate) struct OpenOrigin {
    pub(crate) vendor: String,
    pub(crate) owner_pid: u32,
    /// The owner's start time when the origin opened: a pid that the system
    /// gave again names a process with another one. `None` in a record
    /// written before it was kept, or when the platform cannot tell.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub(crate) owner_created: Option<u64>,
    pub(crate) started: String,
    /// The trees git listed when the origin opened.
    pub(crate) trees: Vec<String>,
    /// The local branches that existed when the origin opened.
    pub(crate) branches: Vec<String>,
}

/// Where the record of the primary `primary` lives.
pub(crate) fn path(primary: &Path) -> PathBuf {
    primary.join(".ralphy").join("agent-worktrees.json")
}

/// Read the record, empty when the file is missing, unreadable, not valid
/// JSON, or of another version: a record that cannot be read gives no origin,
/// so every tree counts as the operator's and none is removed.
pub(crate) fn load(primary: &Path) -> Record {
    let path = path(primary);
    let text = match std::fs::read_to_string(&path) {
        Ok(text) => text,
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => return Record::default(),
        Err(e) => {
            tracing::warn!(error = %e, path = %path.display(), "could not read the origin record");
            return Record::default();
        }
    };
    match serde_json::from_str::<Record>(&text) {
        Ok(record) if record.version == VERSION => record,
        Ok(record) => {
            tracing::warn!(version = record.version, "unknown origin record version");
            Record::default()
        }
        Err(e) => {
            tracing::warn!(error = %e, path = %path.display(), "could not parse the origin record");
            Record::default()
        }
    }
}

/// Load the record, change it with `change`, and save it when it changed,
/// while this process holds the exclusive lock file beside the record: a
/// queue run and a console change the record from two processes, and neither
/// change may be lost.
pub(crate) fn update<T>(
    primary: &Path,
    change: impl FnOnce(&mut Record) -> Result<T>,
) -> Result<T> {
    let lock = lock(primary)?;
    let before = load(primary);
    let mut record = before.clone();
    let value = change(&mut record)?;
    if record != before {
        save(primary, &record)?;
    }
    drop(lock);
    Ok(value)
}

/// Open and lock `.ralphy/agent-worktrees.json.lock`; the lock ends when the
/// file closes.
fn lock(primary: &Path) -> Result<std::fs::File> {
    let path = path(primary).with_extension("json.lock");
    let dir = path.parent().context("the record path has a folder")?;
    std::fs::create_dir_all(dir).with_context(|| format!("creating {}", dir.display()))?;
    let file = std::fs::OpenOptions::new()
        .read(true)
        .write(true)
        .create(true)
        .truncate(false)
        .open(&path)
        .with_context(|| format!("opening {}", path.display()))?;
    file.lock()
        .with_context(|| format!("locking {}", path.display()))?;
    Ok(file)
}

/// Write the record whole: a temp file in the same folder, then a rename, so
/// a reader sees the old record or the new one and never a part of one.
fn save(primary: &Path, record: &Record) -> Result<()> {
    let path = path(primary);
    let dir = path.parent().context("the record path has a folder")?;
    std::fs::create_dir_all(dir).with_context(|| format!("creating {}", dir.display()))?;
    let json = serde_json::to_vec_pretty(record).context("serializing the origin record")?;
    let mut temp = tempfile::NamedTempFile::new_in(dir)
        .with_context(|| format!("creating a temp file in {}", dir.display()))?;
    temp.write_all(&json)
        .context("writing the origin record to its temp file")?;
    temp.persist(&path)
        .with_context(|| format!("replacing {}", path.display()))?;
    Ok(())
}

/// Drop each tree entry whose path git no longer lists (ADR-0100 D5).
pub(crate) fn drop_unlisted(record: &mut Record, listed: &[String]) {
    record.trees.retain(|tree, _| listed.contains(tree));
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn racing_writers_keep_every_update() {
        let dir = tempfile::tempdir().expect("a temp dir");
        let primary = dir.path();
        let writers: Vec<_> = (0..4)
            .map(|n| {
                let primary = primary.to_path_buf();
                std::thread::spawn(move || {
                    update(&primary, |record| {
                        std::thread::sleep(std::time::Duration::from_millis(100));
                        record.trees.insert(format!("tree-{n}"), Vec::new());
                        Ok(())
                    })
                })
            })
            .collect();
        for writer in writers {
            writer
                .join()
                .expect("the writer ends")
                .expect("the update saves");
        }

        let keys: Vec<String> = load(primary).trees.into_keys().collect();
        assert_eq!(keys, ["tree-0", "tree-1", "tree-2", "tree-3"]);
    }
}
