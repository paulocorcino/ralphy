//! The Copilot quota read-out against `copilot_test_child`, a fake
//! `copilot --headless --stdio` that logs its argv and the method of each call
//! to `calls.log` in the temp working directory and answers with `reply.json`
//! from there.
#![expect(
    clippy::tests_outside_test_module,
    reason = "an integration test crate is the test module"
)]

use std::fs;
use std::path::Path;
use std::time::{Duration, Instant};

use ralphy_agent_copilot::read_quota;
use ralphy_core::quota::QuotaFailure;

const CHILD: &str = env!("CARGO_BIN_EXE_copilot_test_child");

const FIXTURE: &str = include_str!("fixtures/get_quota_reply.json");

#[test]
fn the_copilot_read_out_sends_only_the_quota_call() {
    let dir = tempfile::tempdir().expect("a temp dir");
    fs::write(dir.path().join("reply.json"), FIXTURE).expect("the reply is written");

    let reading = read_quota(Path::new(CHILD), dir.path(), Duration::from_secs(20))
        .expect("the fake answers the read-out");

    assert_eq!(reading.limits.len(), 2, "{:?}", reading.limits);
    let log = fs::read_to_string(dir.path().join("calls.log")).expect("the fake logged");
    let lines: Vec<&str> = log.lines().collect();
    assert_eq!(
        lines,
        ["argv --headless --stdio", "ping", "account.getQuota"],
        "{log}"
    );
}

#[test]
fn the_copilot_read_out_stops_at_its_limit() {
    let dir = tempfile::tempdir().expect("a temp dir");
    fs::write(dir.path().join("hang"), "").expect("the hang marker is written");

    let started = Instant::now();
    let result = read_quota(Path::new(CHILD), dir.path(), Duration::from_secs(1));

    assert_eq!(result.err(), Some(QuotaFailure::TimedOut));
    assert!(
        started.elapsed() < Duration::from_secs(8),
        "{:?}",
        started.elapsed()
    );
}

/// An npm CLI starts through `#!/usr/bin/env node`, with `node` in its own
/// folder and that folder not on the `PATH` of the daemon.
#[test]
fn the_copilot_read_out_puts_the_folder_of_the_cli_on_its_path() {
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
