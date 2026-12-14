//! The interactive usage files: the usage snapshots this daemon keeps of the
//! sessions its own scan saw, and their join with the live scan (ADR-0104).

use std::collections::{BTreeMap, HashSet};
use std::io::Write;
use std::path::{Path, PathBuf};
use std::sync::{Mutex, PoisonError};

use serde_json::Value;
use sha2::{Digest, Sha256};

/// The file of the sessions that the scan attributes to no registered repo.
const UNATTRIBUTED: &str = "_unattributed";

/// The folder of the interactive usage files. A subfolder, so the ledger
/// reader (`run_records`) never reads a snapshot as a ledger line.
pub(crate) fn interactive_dir(usage_dir: &Path) -> PathBuf {
    usage_dir.join("interactive")
}

/// One writer of the interactive usage files at a time: the hourly tick and a
/// page read can scan at once, and each reads, compares and appends.
static KEEP_LOCK: Mutex<()> = Mutex::new(());

/// Read the kept snapshots once, append a snapshot of each live record that
/// differs from its session's last one, and return the kept snapshots with the
/// new ones in them. Only this daemon's own scan may be passed here, never a
/// peer's. The second value is how many lines were appended, or the write error.
pub(crate) fn keep_changed(
    usage_dir: &Path,
    live: &[Value],
) -> (BTreeMap<String, Value>, std::io::Result<usize>) {
    let _guard = KEEP_LOCK.lock().unwrap_or_else(PoisonError::into_inner);
    let mut kept = last_snapshots(usage_dir);
    let appended = append_changed(usage_dir, &mut kept, live);
    (kept, appended)
}

fn append_changed(
    usage_dir: &Path,
    kept: &mut BTreeMap<String, Value>,
    live: &[Value],
) -> std::io::Result<usize> {
    let mut by_file: BTreeMap<String, String> = BTreeMap::new();
    let mut appended = 0;
    for record in live {
        let (Some(snapshot), Some(id)) = (snapshot_of(record), record_key(record)) else {
            continue;
        };
        if kept.get(&id).is_some_and(|last| !differs(last, &snapshot)) {
            continue;
        }
        let text = by_file.entry(file_stem(&snapshot)).or_default();
        text.push_str(&snapshot.to_string());
        text.push('\n');
        keep_later(kept, snapshot);
        appended += 1;
    }
    if by_file.is_empty() {
        return Ok(0);
    }
    let dir = interactive_dir(usage_dir);
    std::fs::create_dir_all(&dir)?;
    for (stem, lines) in by_file {
        append_lines(&dir.join(format!("{stem}.jsonl")), &lines)?;
    }
    Ok(appended)
}

/// The last kept snapshot of each session and model, from every interactive usage
/// file. A line that does not parse (such as a truncated last line) is skipped.
/// Across files, the later `last_ts` wins; a tie goes to the line read last.
fn last_snapshots(usage_dir: &Path) -> BTreeMap<String, Value> {
    let mut kept = BTreeMap::new();
    for path in snapshot_files(&interactive_dir(usage_dir)) {
        let content = match std::fs::read_to_string(&path) {
            Ok(content) => content,
            Err(error) => {
                tracing::warn!(%error, path = %path.display(), "failed to read a usage file");
                continue;
            }
        };
        for snapshot in content.lines().filter_map(parse_line) {
            keep_later(&mut kept, snapshot);
        }
    }
    kept
}

/// The `.jsonl` files of `dir`, sorted; a missing folder has none.
fn snapshot_files(dir: &Path) -> Vec<PathBuf> {
    let entries = match std::fs::read_dir(dir) {
        Ok(entries) => entries,
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => return Vec::new(),
        Err(error) => {
            tracing::warn!(%error, path = %dir.display(), "failed to list the usage files");
            return Vec::new();
        }
    };
    let mut paths = Vec::new();
    for entry in entries {
        match entry {
            Ok(entry) => paths.push(entry.path()),
            Err(error) => {
                tracing::warn!(%error, path = %dir.display(), "failed to list a usage file");
            }
        }
    }
    paths.retain(|path| path.extension().and_then(|e| e.to_str()) == Some("jsonl"));
    paths.sort();
    paths
}

/// The interactive usage of this daemon: the live records and the kept
/// snapshots, one per session and model. The later `last_ts` wins and the live record
/// wins a tie. A kept session in the ledger, or older than `since`, is left out.
pub(crate) fn join(
    kept: BTreeMap<String, Value>,
    live: Vec<Value>,
    run_records: &[Value],
    since: Option<&str>,
) -> Vec<Value> {
    let run_ids: HashSet<&str> = run_records.iter().filter_map(session_id).collect();
    let mut joined: BTreeMap<String, Value> = kept
        .into_iter()
        .filter(|(_, snapshot)| !session_id(snapshot).is_some_and(|id| run_ids.contains(id)))
        .filter(|(_, snapshot)| after(snapshot, since))
        .collect();
    let mut unkeyed = Vec::new();
    for record in live {
        let Some(id) = record_key(&record) else {
            unkeyed.push(record);
            continue;
        };
        if joined.get(&id).is_some_and(|kept| later(kept, &record)) {
            continue;
        }
        joined.insert(id, record);
    }
    joined.into_values().chain(unkeyed).collect()
}

fn snapshot_of(record: &Value) -> Option<Value> {
    let object = record.as_object()?;
    let mut snapshot = serde_json::Map::new();
    for field in [
        "session_id",
        "agent",
        "model",
        "project",
        "actor_email",
        "tokens",
        "first_ts",
        "last_ts",
    ] {
        snapshot.insert(
            field.into(),
            object.get(field).cloned().unwrap_or(Value::Null),
        );
    }
    if object.get("lower_bound").and_then(Value::as_bool) == Some(true) {
        snapshot.insert("lower_bound".into(), Value::Bool(true));
    }
    Some(Value::Object(snapshot))
}

/// A new snapshot is kept when its totals changed or, for a session with no
/// token count, when its last timestamp moved later.
fn differs(last: &Value, next: &Value) -> bool {
    if next["tokens"].is_null() && last["tokens"].is_null() {
        return later(next, last);
    }
    last["tokens"] != next["tokens"] || last.get("lower_bound") != next.get("lower_bound")
}

/// The readable project name, then a short sha256 of the raw name: two names
/// that read the same, or a project named like the unattributed file, stay apart.
fn file_stem(snapshot: &Value) -> String {
    let Some(project) = snapshot["project"].as_str().filter(|p| !p.is_empty()) else {
        return UNATTRIBUTED.to_owned();
    };
    let readable: String = project
        .chars()
        .map(|c| match c {
            c if c.is_ascii_alphanumeric() || c == '.' || c == '-' => c,
            _ => '_',
        })
        .collect();
    let digest = Sha256::digest(project.as_bytes());
    format!("{readable}-{}", crate::lower_hex(digest.iter().take(4)))
}

/// Append `lines` to `path`. A file whose last line was cut gets a line break
/// first, so the cut line stays one bad line and the new lines stay whole.
fn append_lines(path: &Path, lines: &str) -> std::io::Result<()> {
    let cut = std::fs::read(path).is_ok_and(|bytes| bytes.last().is_some_and(|b| *b != b'\n'));
    let mut file = std::fs::OpenOptions::new()
        .create(true)
        .append(true)
        .open(path)?;
    if cut {
        file.write_all(b"\n")?;
    }
    file.write_all(lines.as_bytes())
}

fn parse_line(line: &str) -> Option<Value> {
    let value: Value = serde_json::from_str(line.trim()).ok()?;
    session_id(&value)?;
    Some(value)
}

fn keep_later(kept: &mut BTreeMap<String, Value>, snapshot: Value) {
    let Some(id) = record_key(&snapshot) else {
        return;
    };
    if kept.get(&id).is_some_and(|old| later(old, &snapshot)) {
        return;
    }
    kept.insert(id, snapshot);
}

fn after(snapshot: &Value, since: Option<&str>) -> bool {
    let Some(since) = since else {
        return true;
    };
    match (
        ralphy_time::parse_rfc3339(since),
        ralphy_time::parse_rfc3339(last_ts(snapshot)),
    ) {
        (Ok((since, _)), Ok((last, _))) => last >= since,
        _ => true,
    }
}

/// `a` ends after `b`: by parsed time, or by text when either does not parse.
fn later(a: &Value, b: &Value) -> bool {
    match (
        ralphy_time::parse_rfc3339(last_ts(a)),
        ralphy_time::parse_rfc3339(last_ts(b)),
    ) {
        (Ok((a, _)), Ok((b, _))) => a > b,
        _ => last_ts(a) > last_ts(b),
    }
}

/// One record per vendor session and model: the key a snapshot replaces.
fn record_key(record: &Value) -> Option<String> {
    let text = |key: &str| record.get(key).and_then(Value::as_str).unwrap_or("");
    let id = session_id(record)?;
    Some(format!(
        "{}\u{1f}{}\u{1f}{id}",
        text("agent"),
        text("model")
    ))
}

fn session_id(record: &Value) -> Option<&str> {
    record.get("session_id").and_then(Value::as_str)
}

fn last_ts(record: &Value) -> &str {
    record.get("last_ts").and_then(Value::as_str).unwrap_or("")
}

#[cfg(test)]
mod tests;
