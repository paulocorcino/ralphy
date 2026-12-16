//! The record of uses (ADR-0092 D13): one JSON line for each `vault run`, `vault shell` and
//! `vault set` of the CLI, in `<store>/vaults/<id>.uses.jsonl`, owner-only. It lives in the
//! daemon store, not in the vault, and the vault modal shows it. A line names the secret, the
//! profile, the program, its arguments, the time, the origin and the folders of `--in`; never
//! the environment or a value (D14).

use std::io::{Read, Seek, SeekFrom};
use std::path::Path;
use std::sync::{Mutex, PoisonError};

use anyhow::Context;
use serde::{Deserialize, Serialize};

use super::keystore::KeyStore;
use crate::owner_only;

/// The most recent uses the modal shows.
const RECENT: usize = 50;
/// The end of the record that is read for the modal, so a long record is never read whole.
const TAIL_BYTES: u64 = 256 * 1024;
/// The size past which the record keeps only its newest half.
pub(crate) const RECORD_LIMIT: u64 = 1024 * 1024;

/// One write of a record at a time in this daemon, so a trim never drops an append.
static WRITES: Mutex<()> = Mutex::new(());

/// The command of the CLI that used the vault.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub(crate) enum UseVerb {
    Run,
    Shell,
    Set,
}

/// One line of the record.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub(crate) struct Use {
    pub(crate) verb: UseVerb,
    /// The secret, or the secrets of one `run` joined with `, `.
    pub(crate) secret: String,
    pub(crate) program: String,
    pub(crate) args: Vec<String>,
    /// RFC 3339.
    pub(crate) time: String,
    /// The console or run the CLI ran in, or `terminal`.
    pub(crate) origin: String,
    /// The vault profile of a `run` or `shell` that used one (ADR-0092 D17, D18).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub(crate) profile: Option<String>,
    /// The folder `--in` named, and the folder the CLI ran in, of a use with `--in` (D12).
    #[serde(default, rename = "in", skip_serializing_if = "Option::is_none")]
    pub(crate) in_folder: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub(crate) cwd: Option<String>,
}

/// Appends `used` to the record of the vault of `checkout`.
pub(crate) fn record(keys: &KeyStore, checkout: &Path, used: &Use) -> anyhow::Result<()> {
    let path = keys.uses_path(checkout)?;
    if let Some(dir) = path.parent() {
        owner_only::create_owner_only_dir(dir)?;
    }
    let mut line = serde_json::to_vec(used).context("serializing a use of the vault")?;
    line.push(b'\n');
    let _one = WRITES.lock().unwrap_or_else(PoisonError::into_inner);
    owner_only::append_owner_only(&path, &line)?;
    trim(&path)
}

/// Keeps the newest half of a record longer than `RECORD_LIMIT`, from the start of a line.
fn trim(path: &Path) -> anyhow::Result<()> {
    let reading = || format!("reading {}", path.display());
    let len = std::fs::metadata(path).with_context(reading)?.len();
    if len <= RECORD_LIMIT {
        return Ok(());
    }
    let bytes = std::fs::read(path).with_context(reading)?;
    let half = bytes.len() / 2;
    let newer = bytes.get(half..).unwrap_or_default();
    let kept = newer
        .iter()
        .position(|&b| b == b'\n')
        .and_then(|end| newer.get(end + 1..))
        .unwrap_or_default();
    owner_only::write_owner_only(path, kept)
}

/// The most recent uses of the vault of `checkout`, the newest first. A line that does not
/// read is left out.
pub(crate) fn recent(keys: &KeyStore, checkout: &Path) -> anyhow::Result<Vec<Use>> {
    let path = keys.uses_path(checkout)?;
    let mut file = match std::fs::File::open(&path) {
        Ok(file) => file,
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => return Ok(Vec::new()),
        Err(e) => return Err(e).with_context(|| format!("opening {}", path.display())),
    };
    let len = file.metadata().context("reading the record of uses")?.len();
    let start = len.saturating_sub(TAIL_BYTES);
    file.seek(SeekFrom::Start(start))
        .context("reading the record of uses")?;
    let mut bytes = Vec::new();
    file.read_to_end(&mut bytes)
        .context("reading the record of uses")?;
    let text = String::from_utf8_lossy(&bytes);
    // A read that starts inside the file starts inside a line.
    let whole = text.lines().skip(usize::from(start > 0));
    let mut unread = 0_usize;
    let uses: Vec<Use> = whole
        .filter_map(|line| match serde_json::from_str(line) {
            Ok(used) => Some(used),
            Err(_may_quote_the_line) => {
                unread += 1;
                None
            }
        })
        .collect();
    if unread > 0 {
        tracing::warn!(unread, "lines of a record of uses did not read");
    }
    Ok(uses.into_iter().rev().take(RECENT).collect())
}
