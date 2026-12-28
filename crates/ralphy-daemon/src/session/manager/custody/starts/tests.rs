use std::path::PathBuf;

use super::*;

/// An entry as a daemon wrote it before the start marks existed.
fn entry(record: Option<&str>, kind: &str, ended: bool) -> serde_json::Value {
    serde_json::json!({
        "record": record, "session": 1, "repo": "owner/r", "agent": "claude",
        "kind": kind, "checkout": null, "environment": null, "root": null,
        "screen": false, "ended": ended,
    })
}

/// A store whose record has `consoles`, written in the boot `boot`; the path
/// that the manager starts from.
fn store_with(consoles: &[serde_json::Value], boot: Option<&str>) -> (tempfile::TempDir, PathBuf) {
    let dir = tempfile::tempdir().expect("a temp dir");
    let folder = dir.path().join("consoles");
    std::fs::create_dir(&folder).expect("the consoles folder");
    let file = serde_json::json!({ "version": 1, "boot": boot, "consoles": consoles });
    std::fs::write(folder.join("custody.json"), file.to_string()).expect("the record");
    let ids = dir.path().join("daemon-session-id");
    (dir, ids)
}

fn this_boot() -> Option<String> {
    ralphy_proc_util::pid::boot_id()
}

fn to_start(manager: &SessionManager) -> Vec<String> {
    manager.records_to_start().into_iter().collect()
}

#[test]
fn the_agents_that_were_active_are_still_to_start() {
    let consoles = [
        entry(Some("active"), "agent", false),
        entry(Some("asleep"), "agent", true),
        entry(Some("shell"), "console", false),
        entry(None, "agent", false),
    ];
    for boot in [this_boot(), Some("another boot".to_owned())] {
        let (_dir, ids) = store_with(&consoles, boot.as_deref());
        assert_eq!(
            to_start(&SessionManager::continuing(ids.clone())),
            ["active"]
        );
        let next = SessionManager::continuing(ids);
        assert_eq!(to_start(&next), ["active"], "a cut start goes on");
        next.drop_start_mark("asleep");
        assert_eq!(
            to_start(&next),
            ["active"],
            "another console keeps its mark"
        );
        next.drop_start_mark("active");
        assert_eq!(to_start(&next), [""; 0]);
    }
}

#[test]
fn closing_a_console_that_is_still_to_start_takes_its_mark() {
    let consoles = [
        entry(Some("a"), "agent", false),
        entry(Some("b"), "agent", false),
    ];
    let (_dir, ids) = store_with(&consoles, this_boot().as_deref());
    let manager = SessionManager::continuing(ids);
    manager.forget_closed(&["a".to_owned()]);
    assert_eq!(to_start(&manager), ["b"]);
    manager.drop_start_marks();
    assert_eq!(to_start(&manager), [""; 0]);
}

/// Whether each of `starts` daemons in a row, none of which settles, is blocked.
fn crashes(ids: &std::path::Path, starts: usize) -> Vec<bool> {
    (0..starts)
        .map(|_| SessionManager::continuing(ids.to_path_buf()).starts_are_blocked())
        .collect()
}

#[test]
fn two_starts_that_did_not_settle_block_the_next_ones() {
    let (_dir, ids) = store_with(&[], this_boot().as_deref());
    assert_eq!(crashes(&ids, 4), [false, false, true, true]);
    let blocked = SessionManager::continuing(ids.clone());
    assert!(blocked.starts_are_blocked());
    blocked.settle_start();
    assert!(blocked.starts_are_blocked(), "this start keeps its answer");
    assert_eq!(crashes(&ids, 3), [false, false, true], "a settled start");

    SessionManager::continuing(ids.clone()).begin_stop();
    assert_eq!(crashes(&ids, 1), [false], "a stop that was asked for");
}

#[test]
fn a_reboot_ends_the_row_of_starts_that_did_not_settle() {
    let (_dir, ids) = store_with(&[], Some("another boot"));
    let file = ids.with_file_name("consoles").join("custody.json");
    let text = std::fs::read_to_string(&file).expect("the record");
    let text = text.replacen('{', "{\"unsettled_starts\": 7,", 1);
    std::fs::write(&file, text).expect("the record");
    assert!(!SessionManager::continuing(ids).starts_are_blocked());
}
