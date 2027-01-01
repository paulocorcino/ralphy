//! The Codex quota read-out against `codex_test_child`, a fake
//! `codex app-server` that logs its argv and stdin lines to `calls.log` in the
//! temp working directory and answers with `reply.json` from there.
#![expect(
    clippy::tests_outside_test_module,
    reason = "an integration test crate is the test module"
)]

use std::fs;
use std::path::Path;
use std::time::{Duration, Instant};

use ralphy_agent_codex::read_quota;
use ralphy_core::quota::QuotaFailure;
use serde_json::Value;

const CHILD: &str = env!("CARGO_BIN_EXE_codex_test_child");

const FIXTURE: &str = include_str!("fixtures/rate_limits_read.json");

fn read(path: &Path) -> String {
    fs::read_to_string(path).expect("the test child wrote the file")
}

#[test]
fn the_codex_read_out_sends_only_the_rate_limit_calls() {
    let dir = tempfile::tempdir().expect("a temp dir");
    fs::write(dir.path().join("reply.json"), FIXTURE).expect("the reply is written");

    let reading = read_quota(Path::new(CHILD), dir.path(), Duration::from_secs(20))
        .expect("the fake answers the read-out");

    assert_eq!(reading.limits.len(), 2);
    let log = read(&dir.path().join("calls.log"));
    let argv: Vec<&str> = log
        .lines()
        .filter_map(|l| l.strip_prefix("argv "))
        .collect();
    assert_eq!(argv, ["app-server"]);
    let methods: Vec<String> = log
        .lines()
        .filter_map(|l| l.strip_prefix("stdin "))
        .map(|l| {
            let request: Value = serde_json::from_str(l).expect("each line is JSON");
            request["method"]
                .as_str()
                .expect("each line names a method")
                .to_owned()
        })
        .collect();
    assert_eq!(
        methods,
        ["initialize", "initialized", "account/rateLimits/read"]
    );
}

#[test]
fn a_silent_codex_is_stopped_at_the_read_limit() {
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
fn the_codex_read_out_puts_the_folder_of_the_cli_on_its_path() {
    let dir = tempfile::tempdir().expect("a temp dir");
    fs::write(dir.path().join("reply.json"), FIXTURE).expect("the reply is written");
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
