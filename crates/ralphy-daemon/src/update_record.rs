//! `update-record.json`: the update that changes the binary of this daemon (ADR-0056 §13).
//!
//! The process that changes the binary writes it, and the daemon that starts on the new binary
//! reads it. The two can be different versions, so the format changes only by addition.

use std::path::{Path, PathBuf};

use anyhow::{Context, Result};
use serde::{Deserialize, Serialize};

/// What the update found, what it wants, and how it ended.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct UpdateRecord {
    /// The version that the new daemon must answer with.
    pub expected: String,
    pub before: Before,
    pub writer: Writer,
    /// The new binary is where the old one was.
    #[serde(default)]
    pub in_place: bool,
    /// `None` until the update ended.
    #[serde(default)]
    pub result: Option<UpdateResult>,
}

/// The daemon that ran before the update; going back restores it.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Before {
    /// `None` when no daemon ran.
    pub program: Option<PathBuf>,
    pub args: Vec<String>,
    /// Whether the daemon started at sign-in.
    pub autostart: bool,
}

/// The process that runs the update. A process id alone can name another program later.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Writer {
    pub pid: u32,
    /// When it started, in the unit of this system; `None` when it cannot be read.
    pub started: Option<u64>,
    /// The boot of the system it runs in, where the start time counts from the boot.
    #[serde(default)]
    pub boot: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct UpdateResult {
    /// The new daemon answered with the expected version.
    pub healthy: bool,
    /// Why the new version does not run.
    #[serde(default)]
    pub why: Option<String>,
}

impl Writer {
    pub fn this_process() -> Writer {
        let pid = std::process::id();
        Writer {
            pid,
            started: ralphy_proc_util::pid::process_created(pid),
            boot: ralphy_proc_util::pid::boot_id(),
        }
    }

    pub fn is_alive(&self) -> bool {
        ralphy_proc_util::pid::pid_is_alive(self.pid)
            && ralphy_proc_util::pid::process_created(self.pid) == self.started
            && ralphy_proc_util::pid::boot_id() == self.boot
    }
}

impl UpdateRecord {
    /// Whether the old binary can still come back. An update whose process ended with no
    /// result does not go back any more.
    pub fn in_progress(&self) -> bool {
        self.result.is_none() && self.writer.is_alive()
    }

    /// Writes the record in one step: a reader sees the one before or this one.
    pub fn write_in(&self, store: &Path) -> Result<()> {
        let path = path_in(store);
        let text = serde_json::to_vec(self).context("serializing the update record")?;
        let temporary = path.with_extension(format!("{}.tmp", std::process::id()));
        std::fs::write(&temporary, text)
            .with_context(|| format!("writing {}", temporary.display()))?;
        std::fs::rename(&temporary, &path).with_context(|| format!("writing {}", path.display()))
    }
}

/// Take the update of `store` for this process, held while the returned file is open. Two
/// updates at once can leave no binary.
pub fn own_update(store: &Path) -> Result<std::fs::File> {
    crate::pidfile::exclusive(&store.join("update.lock"))?
        .context("another update of this computer is running")
}

fn path_in(store: &Path) -> PathBuf {
    store.join("update-record.json")
}

/// The bytes of a file of the store; `None` when nothing wrote it yet.
pub(crate) fn read_if_there(path: &Path) -> Result<Option<Vec<u8>>> {
    match std::fs::read(path) {
        Ok(bytes) => Ok(Some(bytes)),
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => Ok(None),
        Err(e) => Err(e).with_context(|| format!("reading {}", path.display())),
    }
}

/// The record in `store`; `None` when no update wrote one.
pub fn read_in(store: &Path) -> Result<Option<UpdateRecord>> {
    let path = path_in(store);
    let Some(text) = read_if_there(&path)? else {
        return Ok(None);
    };
    serde_json::from_slice(&text)
        .map(Some)
        .with_context(|| format!("reading {}", path.display()))
}

/// Whether an update of `store` can still go back to the old binary. A record that cannot be
/// read holds nothing back: it would hold the sealing back for ever.
pub fn in_progress_in(store: &Path) -> bool {
    match read_in(store) {
        Ok(record) => record.is_some_and(|record| record.in_progress()),
        Err(e) => {
            tracing::warn!(error = %format!("{e:#}"), "the update record is not used");
            false
        }
    }
}

/// Whether the last update of `store` gave the old binary back.
pub fn went_back_in(store: &Path) -> bool {
    let result = read_in(store).ok().flatten().and_then(|r| r.result);
    result.is_some_and(|result| !result.healthy)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn record(writer: Writer, result: Option<UpdateResult>) -> UpdateRecord {
        UpdateRecord {
            expected: "v0.1.0-rc.52".to_owned(),
            before: Before {
                program: None,
                args: Vec::new(),
                autostart: false,
            },
            writer,
            in_place: false,
            result,
        }
    }

    #[test]
    fn one_process_at_a_time_updates_a_store() {
        let store = tempfile::tempdir().expect("a store");
        let first = own_update(store.path()).expect("the first update");
        let second = own_update(store.path()).expect_err("a second one is refused");
        assert!(second.to_string().contains("another update"), "{second}");
        drop(first);
        own_update(store.path()).expect("the store is free again");
    }

    #[test]
    fn an_update_is_in_progress_until_its_result_or_the_end_of_its_process() {
        let store = tempfile::tempdir().expect("a store");
        assert!(!in_progress_in(store.path()), "no update wrote a record");
        let healthy = UpdateResult {
            healthy: true,
            why: None,
        };
        // The number of a process that ended can name another one, which started later.
        let another = Writer {
            started: Some(1),
            ..Writer::this_process()
        };
        for (writer, result, want) in [
            (Writer::this_process(), None, true),
            (Writer::this_process(), Some(healthy), false),
            (another, None, false),
        ] {
            let record = record(writer, result);
            record.write_in(store.path()).expect("the record");
            assert_eq!(in_progress_in(store.path()), want, "{record:?}");
            assert!(!went_back_in(store.path()), "{record:?}");
        }
        let back = UpdateResult {
            healthy: false,
            why: None,
        };
        let back = record(Writer::this_process(), Some(back));
        back.write_in(store.path()).expect("the record");
        assert!(went_back_in(store.path()));
    }
}
