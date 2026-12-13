//! The Antigravity quota read-out against `agy_test_child`, which answers the
//! read-out with `quota_reply.json` of the owned root and logs its argv and
//! its updater variable to `quota_call.log` there.
#![expect(
    clippy::tests_outside_test_module,
    reason = "an integration test crate is the test module"
)]

use std::fs;
use std::path::{Path, PathBuf};
use std::time::Duration;

use ralphy_agent_antigravity::read_quota;

const CHILD: &str = env!("CARGO_BIN_EXE_agy_test_child");

const REPLY: &str = include_str!("fixtures/quota_report.json");

/// Reads the quota of the fake in a temp root and returns the call log.
fn call_log() -> (String, PathBuf) {
    let dir = tempfile::tempdir().expect("a temp dir");
    let root = dir.path().join("root");
    fs::create_dir_all(&root).expect("the root is made");
    fs::write(root.join("quota_reply.json"), REPLY).expect("the reply is written");
    let reading = read_quota(Path::new(CHILD), &root, dir.path(), Duration::from_secs(20))
        .expect("the fake answers the read-out");
    assert_eq!(reading.limits.len(), 5);
    let log = fs::read_to_string(root.join("quota_call.log")).expect("the fake logged the call");
    (log, root)
}

#[test]
fn the_antigravity_quota_read_turns_auto_update_off() {
    let (log, _) = call_log();
    assert!(log.lines().any(|l| l == "auto_update_off true"), "{log}");
}

#[test]
fn the_antigravity_quota_read_runs_in_the_owned_root() {
    let (log, root) = call_log();
    let argv = log
        .lines()
        .find_map(|l| l.strip_prefix("argv "))
        .expect("the fake logged its argv");
    let expected = format!(
        "--gemini_dir={} -p /quota --output-format json",
        root.display()
    );
    assert_eq!(argv, expected);
    assert!(!argv.contains("--model"));
}
