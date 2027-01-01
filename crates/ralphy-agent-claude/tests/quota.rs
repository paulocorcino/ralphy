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
use ralphy_core::quota::QuotaFailure;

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
fn a_silent_claude_cli_times_out_without_a_lock() {
    let dir = tempfile::tempdir().expect("a temp dir");
    fs::write(dir.path().join("silent"), "").expect("the scenario is written");
    let limit = Duration::from_secs(1);

    let started = Instant::now();
    let got = read_quota(Path::new(CHILD), dir.path(), limit);
    let took = started.elapsed();

    assert_eq!(got, Err(QuotaFailure::TimedOut));
    assert!(took < limit + Duration::from_secs(2), "took {took:?}");
    let pid: u32 = read(&dir.path().join("pid")).trim().parse().expect("a pid");
    assert!(!ralphy_proc_util::pid_is_alive(pid), "the fake still runs");
}

/// An npm CLI starts through `#!/usr/bin/env node`, with `node` in its own
/// folder and that folder not on the `PATH` of the daemon.
#[test]
fn the_claude_read_out_puts_the_folder_of_the_cli_on_its_path() {
    let dir = tempfile::tempdir().expect("a temp dir");
    fs::write(dir.path().join("reply.json"), REPLY).expect("the reply is written");
    // A hard link needs the file system of the child, and cargo already has the
    // child's own folder on `PATH`.
    let beside = Path::new(CHILD).parent().expect("the child has a folder");
    let bin = tempfile::tempdir_in(beside).expect("a folder for the CLI");
    let program = bin
        .path()
        .join(Path::new(CHILD).file_name().expect("a file name"));
    fs::hard_link(CHILD, &program).expect("the child is linked");

    read_quota(&program, dir.path(), Duration::from_secs(20)).expect("the fake answers");

    let path = fs::read_to_string(dir.path().join("path")).expect("the fake wrote its PATH");
    assert!(
        std::env::split_paths(&path).any(|entry| entry == bin.path()),
        "{path}"
    );
}
