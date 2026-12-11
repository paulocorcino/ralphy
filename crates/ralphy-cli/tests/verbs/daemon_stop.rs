//! `ralphy daemon stop` ends the daemon of its store. Each test uses its own
//! temp store and a free port, and ends only the child it started, through its
//! handle.

use std::net::{Ipv4Addr, TcpListener};
use std::path::Path;
use std::process::{Command, Output, Stdio};
use std::time::{Duration, Instant};

const START_WAIT: Duration = Duration::from_secs(20);
const EXIT_WAIT: Duration = Duration::from_secs(10);
const POLL: Duration = Duration::from_millis(100);

fn free_port() -> u16 {
    let listener = TcpListener::bind((Ipv4Addr::LOCALHOST, 0)).expect("bind a free port");
    listener.local_addr().expect("local addr").port()
}

/// `cmd` with every store of Ralphy moved into `store`.
fn in_store<'a>(cmd: &'a mut Command, store: &Path) -> &'a mut Command {
    cmd.env("RALPHY_DAEMON_DIR", store)
        .env("RALPHY_USAGE_DIR", store.join("usage"))
        .env("RALPHY_EVENTS_DIR", store.join("events"))
}

fn wait_until(limit: Duration, mut done: impl FnMut() -> bool) -> bool {
    let deadline = Instant::now() + limit;
    while Instant::now() < deadline {
        if done() {
            return true;
        }
        std::thread::sleep(POLL);
    }
    done()
}

fn daemon_stop(store: &Path, args: &[&str]) -> Output {
    in_store(
        crate::support::ralphy_command()
            .args(["daemon", "stop"])
            .args(args),
        store,
    )
    .stdin(Stdio::null())
    .output()
    .expect("spawn ralphy daemon stop")
}

#[test]
fn daemon_stop_stops_a_daemon_of_a_scratch_store() {
    let store = tempfile::tempdir().unwrap();
    let port = free_port().to_string();
    let mut child = in_store(
        crate::support::ralphy_command().args(["daemon", "--port", &port]),
        store.path(),
    )
    .stdin(Stdio::null())
    .stdout(Stdio::null())
    .stderr(Stdio::null())
    .spawn()
    .expect("spawn ralphy daemon");
    // The record is complete once its last line, the port argument, is written.
    let last_line = format!("arg={port}\n");
    let pid_file = store.path().join("daemon.pid");
    let recorded = wait_until(START_WAIT, || {
        std::fs::read_to_string(&pid_file).is_ok_and(|text| text.ends_with(&last_line))
    });
    if !recorded {
        crate::support::release(child);
        panic!("the daemon wrote no daemon.pid within {START_WAIT:?}");
    }

    // On Unix the killed daemon stays a zombie, which `kill(pid, 0)` counts as
    // alive, until this test reaps it: the stop runs while the test waits.
    let store_path = store.path().to_path_buf();
    let stop = std::thread::spawn(move || daemon_stop(&store_path, &["--yes"]));
    let exited = wait_until(EXIT_WAIT, || matches!(child.try_wait(), Ok(Some(_))));
    if !exited {
        crate::support::release(child);
    }
    let out = stop.join().expect("the stop thread does not panic");

    let stdout = String::from_utf8_lossy(&out.stdout);
    let stderr = String::from_utf8_lossy(&out.stderr);
    assert!(out.status.success(), "stdout: {stdout}\nstderr: {stderr}");
    assert!(stdout.contains("stopped the daemon"), "stdout: {stdout}");
    assert!(exited, "the daemon still runs {EXIT_WAIT:?} after the stop");
}

#[test]
fn daemon_stop_with_no_daemon_says_so_and_exits_0() {
    let store = tempfile::tempdir().unwrap();
    // Without a stored port the command asks the default port, where the
    // daemon of this machine may answer.
    std::fs::write(
        store.path().join("daemon.toml"),
        format!("port = {}\n", free_port()),
    )
    .expect("write the port");
    let out = daemon_stop(store.path(), &[]);
    let stdout = String::from_utf8_lossy(&out.stdout);
    let stderr = String::from_utf8_lossy(&out.stderr);
    assert!(out.status.success(), "stdout: {stdout}\nstderr: {stderr}");
    assert!(stdout.contains("no daemon was running"), "stdout: {stdout}");
}
