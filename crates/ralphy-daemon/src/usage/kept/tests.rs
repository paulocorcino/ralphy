use super::*;
use serde_json::json;

fn record(id: &str, project: Option<&str>, input: u64, last: &str) -> Value {
    json!({
        "agent": "claude", "model": "claude-opus-4-8", "session_id": id,
        "project": project, "actor_email": null,
        "tokens": {"input": input, "output": 1, "cache_read": 0, "cache_creation": 0},
        "first_ts": "2026-07-10T09:00:00Z", "last_ts": last, "lower_bound": false,
    })
}

fn keep(kept: &mut BTreeMap<String, Value>, snapshot: Value) {
    kept.insert(record_key(&snapshot).unwrap(), snapshot);
}

fn by_id<'a>(kept: &'a BTreeMap<String, Value>, id: &str) -> &'a Value {
    kept.values().find(|r| r["session_id"] == id).unwrap()
}

fn kept_of(dir: &Path, id: &str) -> Value {
    by_id(&last_snapshots(dir), id).clone()
}

fn lines(path: &Path) -> usize {
    std::fs::read_to_string(path).map_or(0, |s| s.lines().count())
}

#[test]
fn snapshots_round_trip_into_one_file_per_repo_and_one_unattributed() {
    let dir = tempfile::tempdir().unwrap();
    let live = [
        record("a", Some("owner/repo"), 10, "2026-07-10T10:00:00Z"),
        record("b", None, 20, "2026-07-10T10:00:00Z"),
    ];
    assert_eq!(append_changed(dir.path(), &live).unwrap(), 2);

    let folder = dir.path().join("interactive");
    assert_eq!(lines(&folder.join("owner_repo.jsonl")), 1);
    assert_eq!(lines(&folder.join("_unattributed.jsonl")), 1);
    let kept = last_snapshots(dir.path());
    assert_eq!(by_id(&kept, "a")["tokens"]["input"], 10);
    assert_eq!(by_id(&kept, "a")["project"], "owner/repo");
    assert_eq!(by_id(&kept, "b")["first_ts"], "2026-07-10T09:00:00Z");
    assert!(!by_id(&kept, "a").to_string().contains("usd"));
    assert_eq!(
        crate::usage::run_records(dir.path(), None),
        Vec::<Value>::new()
    );
}

#[test]
fn the_same_scan_twice_appends_nothing_and_growth_appends_one_line() {
    let dir = tempfile::tempdir().unwrap();
    let first = [record("a", None, 10, "2026-07-10T10:00:00Z")];
    append_changed(dir.path(), &first).unwrap();
    assert_eq!(append_changed(dir.path(), &first).unwrap(), 0);

    let grown = [record("a", None, 15, "2026-07-10T11:00:00Z")];
    assert_eq!(append_changed(dir.path(), &grown).unwrap(), 1);
    let file = dir.path().join("interactive").join("_unattributed.jsonl");
    assert_eq!(lines(&file), 2);
    assert_eq!(kept_of(dir.path(), "a")["tokens"]["input"], 15);
}

#[test]
fn a_session_with_no_token_count_is_kept_when_its_last_time_moves() {
    let dir = tempfile::tempdir().unwrap();
    let mut cursor = record("c", None, 0, "2026-07-10T10:00:00Z");
    cursor["tokens"] = Value::Null;
    append_changed(dir.path(), std::slice::from_ref(&cursor)).unwrap();
    assert_eq!(
        append_changed(dir.path(), std::slice::from_ref(&cursor)).unwrap(),
        0
    );
    cursor["last_ts"] = json!("2026-07-10T12:00:00Z");
    assert_eq!(append_changed(dir.path(), &[cursor]).unwrap(), 1);

    let kept = &kept_of(dir.path(), "c");
    assert!(kept["tokens"].is_null());
    assert_eq!(kept["last_ts"], "2026-07-10T12:00:00Z");
}

#[test]
fn a_lower_bound_mark_survives_the_file() {
    let dir = tempfile::tempdir().unwrap();
    let mut agy = record("g", None, 5, "2026-07-10T10:00:00Z");
    agy["lower_bound"] = json!(true);
    append_changed(dir.path(), &[agy]).unwrap();
    assert_eq!(kept_of(dir.path(), "g")["lower_bound"], true);
}

#[test]
fn a_truncated_last_line_is_skipped_and_the_next_append_stays_whole() {
    let dir = tempfile::tempdir().unwrap();
    append_changed(dir.path(), &[record("a", None, 10, "2026-07-10T10:00:00Z")]).unwrap();
    let file = dir.path().join("interactive").join("_unattributed.jsonl");
    let mut bytes = std::fs::read(&file).unwrap();
    bytes.extend_from_slice(b"{\"session_id\":\"a\",\"tokens\":{\"inp");
    std::fs::write(&file, bytes).unwrap();
    assert_eq!(kept_of(dir.path(), "a")["tokens"]["input"], 10);

    append_changed(dir.path(), &[record("b", None, 3, "2026-07-10T10:00:00Z")]).unwrap();
    assert_eq!(kept_of(dir.path(), "b")["tokens"]["input"], 3);
}

#[test]
fn the_join_keeps_the_later_record_and_the_live_one_on_a_tie() {
    let mut kept = BTreeMap::new();
    keep(&mut kept, record("late", None, 99, "2026-07-10T12:00:00Z"));
    keep(&mut kept, record("tie", None, 1, "2026-07-10T10:00:00Z"));
    keep(&mut kept, record("gone", None, 7, "2026-07-01T10:00:00Z"));
    let live = vec![
        record("late", None, 50, "2026-07-10T11:00:00Z"),
        record("tie", None, 2, "2026-07-10T10:00:00Z"),
    ];
    let joined = join(kept, live, &[], None);
    let input = |id: &str| {
        joined
            .iter()
            .find(|r| r["session_id"] == id)
            .map(|r| r["tokens"]["input"].clone())
    };
    assert_eq!(joined.len(), 3);
    assert_eq!(input("late"), Some(json!(99)));
    assert_eq!(input("tie"), Some(json!(2)));
    assert_eq!(input("gone"), Some(json!(7)));
}

#[test]
fn the_join_leaves_out_a_kept_session_of_the_ledger_or_before_since() {
    let mut kept = BTreeMap::new();
    keep(&mut kept, record("run", None, 1, "2026-07-10T10:00:00Z"));
    keep(&mut kept, record("old", None, 1, "2026-06-01T10:00:00Z"));
    let ledger = [json!({"session_id": "run", "ts": "2026-07-10T10:00:00Z"})];
    let joined = join(kept, Vec::new(), &ledger, Some("2026-07-01T00:00:00Z"));
    assert!(joined.is_empty(), "{joined:?}");
}

#[test]
fn a_session_pruned_from_the_vendor_store_stays_in_the_local_usage() {
    let usage_dir = tempfile::tempdir().unwrap();
    let claude_dir = tempfile::tempdir().unwrap();
    let ws = claude_dir.path().join("ws-key");
    std::fs::create_dir_all(&ws).unwrap();
    let transcript = ws.join("int-sess.jsonl");
    std::fs::write(
        &transcript,
        "{\"requestId\":\"r1\",\"timestamp\":\"2026-07-10T10:00:00Z\",\"message\":{\"id\":\
        \"m1\",\"model\":\"claude-opus-4-8\",\"usage\":{\"input_tokens\":10,\
        \"output_tokens\":1,\"cache_read_input_tokens\":0,\"cache_creation_input_tokens\":0}}}",
    )
    .unwrap();
    let stores = crate::StorePaths {
        claude_projects_dir: claude_dir.path().to_path_buf(),
        ..Default::default()
    };
    let registry = crate::registry::RegistryStore::default();
    let mut memo = ralphy_usage_scan::FileMemo::default();
    crate::usage::keep_interactive_usage(&mut memo, usage_dir.path(), &stores, &registry);
    std::fs::remove_file(&transcript).unwrap();

    let usage = crate::usage::local_contribution(usage_dir.path(), &stores, &registry, None, None);
    assert_eq!(usage.interactive.len(), 1, "{:?}", usage.interactive);
    assert_eq!(usage.interactive[0]["session_id"], "int-sess");
    assert_eq!(usage.interactive[0]["tokens"]["input"], 10);
}

#[test]
fn each_model_of_one_session_keeps_its_own_snapshot() {
    let dir = tempfile::tempdir().unwrap();
    let mut other = record("a", None, 3, "2026-07-10T10:00:00Z");
    other["model"] = json!("claude-haiku-4-5");
    let live = [record("a", None, 10, "2026-07-10T10:00:00Z"), other];
    append_changed(dir.path(), &live).unwrap();
    assert_eq!(last_snapshots(dir.path()).len(), 2);
}
