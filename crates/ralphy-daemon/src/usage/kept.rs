//! The interactive usage files: the usage snapshots this daemon keeps of the
//! sessions its own scan saw, and their join with the live scan (ADR-0104).

use std::collections::{BTreeMap, HashSet};
use std::io::Write;
use std::path::{Path, PathBuf};

use serde_json::Value;

/// The file of the sessions that the scan attributes to no registered repo.
const UNATTRIBUTED: &str = "_unattributed";

/// The folder of the interactive usage files. A subfolder, so the ledger
/// reader (`run_records`) never reads a snapshot as a ledger line.
pub(crate) fn interactive_dir(usage_dir: &Path) -> PathBuf {
    usage_dir.join("interactive")
}

/// Append a snapshot of each live record that differs from the last kept
/// snapshot of its session. Returns how many lines were appended. Only the
/// records of this daemon's own scan may be passed here, never a peer's.
pub(crate) fn append_changed(usage_dir: &Path, live: &[Value]) -> std::io::Result<usize> {
    let kept = last_snapshots(usage_dir);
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
pub(crate) fn last_snapshots(usage_dir: &Path) -> BTreeMap<String, Value> {
    let mut kept = BTreeMap::new();
    let Ok(entries) = std::fs::read_dir(interactive_dir(usage_dir)) else {
        return kept;
    };
    let mut paths: Vec<PathBuf> = entries.flatten().map(|e| e.path()).collect();
    paths.sort();
    for path in paths {
        if path.extension().and_then(|e| e.to_str()) != Some("jsonl") {
            continue;
        }
        let Ok(content) = std::fs::read_to_string(&path) else {
            continue;
        };
        for snapshot in content.lines().filter_map(parse_line) {
            keep_later(&mut kept, snapshot);
        }
    }
    kept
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

fn file_stem(snapshot: &Value) -> String {
    match snapshot["project"].as_str() {
        Some(project) if !project.is_empty() => project
            .chars()
            .map(|c| {
                if c.is_ascii_alphanumeric() || c == '.' || c == '-' {
                    c
                } else {
                    '_'
                }
            })
            .collect(),
        _ => UNATTRIBUTED.to_owned(),
    }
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
