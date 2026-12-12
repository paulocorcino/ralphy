//! The Claude quota read-out against `claude_test_child`, a fake
//! `claude -p /usage` that logs its argv and cwd to `calls.log` in the temp
//! working directory and prints `reply.json` from there.
#![expect(
    clippy::tests_outside_test_module,
    reason = "an integration test crate is the test module"
)]

use std::fs;
use std::path::Path;
use std::time::{Duration, Instant};

use ralphy_agent_claude::read_quota;
use ralphy_core::quota::{LockReason, QuotaFailure};

const CHILD: &str = env!("CARGO_BIN_EXE_claude_test_child");

/// A safe reply with one weekly limit.
const REPLY: &str = concat!(
    r#"{"num_turns":0,"total_cost_usd":0,"local_command":"usage","#,
    r#""usage":{"input_tokens":0,"output_tokens":0,"#,
    r#""cache_creation_input_tokens":0,"cache_read_input_tokens":0},"#,
    r#""result":"Current week (all models): 30% used · resets Dec 17, 12pm (UTC)"}"#,
);

fn read(path: &Path) -> String {
    fs::read_to_string(path).expect("the test child wrote the file")
}

#[test]
fn the_claude_read_out_runs_with_the_exact_arguments() {
    let dir = tempfile::tempdir().expect("a temp dir");
    fs::write(dir.path().join("reply.json"), REPLY).expect("the reply is written");

    let reading = read_quota(Path::new(CHILD), dir.path(), Duration::from_secs(20))
        .expect("the fake answers the read-out");

    assert_eq!(reading.limits.len(), 1);
    let log = read(&dir.path().join("calls.log"));
    let argv = log
        .lines()
        .find_map(|l| l.strip_prefix("argv "))
        .expect("the child logged its argv");
    let argv: Vec<String> = serde_json::from_str(argv).expect("the argv is JSON");
    let expected = [
        "-p",
        "/usage",
        "--safe-mode",
        "--model",
        "haiku",
        "--tools",
        "",
        "--strict-mcp-config",
        "--max-turns",
        "1",
        "--max-budget-usd",
        "0.01",
        "--no-session-persistence",
        "--output-format",
        "json",
    ];
    assert_eq!(argv, expected);
    let cwd = log
        .lines()
        .find_map(|l| l.strip_prefix("cwd "))
        .expect("the child logged its cwd");
    let same = |p: &Path| fs::canonicalize(p).expect("the folder exists");
    assert_eq!(same(Path::new(cwd)), same(dir.path()));
}

#[test]
fn every_unsafe_claude_reply_locks_the_read_out_when_the_cli_is_silent() {
    let dir = tempfile::tempdir().expect("a temp dir");
    fs::write(dir.path().join("silent"), "").expect("the scenario is written");
    let limit = Duration::from_secs(1);

    let started = Instant::now();
    let got = read_quota(Path::new(CHILD), dir.path(), limit);
    let took = started.elapsed();

    assert_eq!(got, Err(QuotaFailure::Locked(LockReason::TimedOut)));
    assert!(took < limit + Duration::from_secs(2), "took {took:?}");
    let pid: u32 = read(&dir.path().join("pid")).trim().parse().expect("a pid");
    assert!(!ralphy_proc_util::pid_is_alive(pid), "the fake still runs");
}
