//! `ralphy daemon stop` ends the daemon of its store. Each test uses its own
//! temp store and a free port, and ends only the child it started, through its
//! handle.

use std::net::{Ipv4Addr, TcpListener};
use std::path::Path;
use std::process::{Child, Command, ExitStatus, Output, Stdio};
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

/// A daemon of `store` on a free port, once it has recorded itself, and that port.
fn start_daemon(store: &Path) -> (Child, u16) {
    let number = free_port();
    let port = number.to_string();
    let child = in_store(
        crate::support::ralphy_command().args(["daemon", "--port", &port]),
        store,
    )
    .stdin(Stdio::null())
    .stdout(Stdio::null())
    .stderr(Stdio::null())
    .spawn()
    .expect("spawn ralphy daemon");
    // The record is complete once its last line, the port argument, is written.
    let last_line = format!("arg={port}\n");
    let pid_file = store.join("daemon.pid");
    let recorded = wait_until(START_WAIT, || {
        std::fs::read_to_string(&pid_file).is_ok_and(|text| text.ends_with(&last_line))
    });
    let started = if recorded {
        Some((child, number))
    } else {
        crate::support::release(child);
        None
    };
    started.expect("the daemon writes daemon.pid within 20 s")
}

/// Runs `ralphy daemon stop` with `args` until `child` ends: the output of the command, and how
/// the daemon ended.
fn stop_and_wait(store: &Path, args: &'static [&str], mut child: Child) -> (Output, ExitStatus) {
    // On Unix the killed daemon stays a zombie, which `kill(pid, 0)` counts as
    // alive, until this test reaps it: the stop runs while the test waits.
    let store_path = store.to_path_buf();
    let stop = std::thread::spawn(move || daemon_stop(&store_path, args));
    let mut ended = None;
    wait_until(EXIT_WAIT, || {
        ended = child.try_wait().ok().flatten();
        ended.is_some()
    });
    if ended.is_none() {
        crate::support::release(child);
    }
    let out = stop.join().expect("the stop thread does not panic");
    let ended = ended.expect("the daemon ends within 10 s of the stop");
    (out, ended)
}

fn assert_stopped(out: &Output) {
    let stdout = String::from_utf8_lossy(&out.stdout);
    let stderr = String::from_utf8_lossy(&out.stderr);
    assert!(out.status.success(), "stdout: {stdout}\nstderr: {stderr}");
    assert!(stdout.contains("stopped the daemon"), "stdout: {stdout}");
}

#[test]
fn daemon_stop_stops_a_daemon_of_a_scratch_store() {
    let store = tempfile::tempdir().unwrap();
    let (child, _) = start_daemon(store.path());
    assert_stopped(&stop_and_wait(store.path(), &["--yes"], child).0);
}

/// `ralphy daemon require-token off` counts from the next start: the daemon that runs still asks
/// for the token.
#[test]
fn a_command_reaches_a_daemon_that_still_asks_for_the_token() {
    use ralphy_daemon::auth;

    let root = tempfile::tempdir().unwrap();
    let store = root.path();
    auth::ensure_token_at(&auth::token_path_in(store)).expect("the token");
    auth::set_require_token_in(store, true).expect("the marker");
    let (child, port) = start_daemon(store);
    // It answers once it has read the marker.
    let (status, _) = crate::daemon_first_start::get(port, "/api/sessions");
    assert_eq!(status, 401, "the daemon asks for the token");
    auth::set_require_token_in(store, false).expect("no marker");

    let mut list = crate::support::ralphy_command();
    let list = in_store(list.args(["vault", "list"]).current_dir(store), store);
    let list = list.output().expect("spawn ralphy vault list");
    let mut consoles = crate::support::ralphy_command();
    let consoles = in_store(consoles.args(["console", "list"]), store);
    let consoles = consoles.output().expect("spawn ralphy console list");
    // With no terminal and no `--yes`, the stop goes on only when it counted no console.
    let (out, ended) = stop_and_wait(store, &[], child);

    let said = String::from_utf8_lossy(&list.stderr);
    assert!(said.contains("not in a project the daemon knows"), "{said}");
    assert!(consoles.status.success(), "{consoles:?}");
    assert_stopped(&out);
    assert!(ended.success(), "the daemon was killed: {ended}");
}

/// Another account of a shared computer can hold the port while this daemon is off.
#[test]
fn a_stranger_on_the_port_that_answers_401_gets_no_token() {
    use std::io::{Read, Write};

    let root = tempfile::tempdir().unwrap();
    let store = root.path();
    let path = ralphy_daemon::auth::token_path_in(store);
    let (token, _) = ralphy_daemon::auth::ensure_token_at(&path).expect("the token");
    let stranger = TcpListener::bind((Ipv4Addr::LOCALHOST, 0)).expect("bind a free port");
    let port = stranger.local_addr().unwrap().port();
    std::fs::write(store.join("daemon.toml"), format!("port = {port}\n")).expect("the port");
    let (heard, requests) = std::sync::mpsc::channel();
    std::thread::spawn(move || {
        for stream in stranger.incoming() {
            let mut stream = stream.expect("a request");
            let mut request = [0; 4096];
            let n = stream.read(&mut request).expect("the head of the request");
            heard
                .send(String::from_utf8_lossy(&request[..n]).into_owned())
                .expect("the test waits");
            let refused =
                "HTTP/1.1 401 Unauthorized\r\ncontent-length: 0\r\nconnection: close\r\n\r\n";
            stream.write_all(refused.as_bytes()).expect("the reply");
        }
    });

    let mut list = crate::support::ralphy_command();
    let list = in_store(list.args(["vault", "list"]).current_dir(store), store);
    assert!(!list
        .output()
        .expect("spawn ralphy vault list")
        .status
        .success());

    let requests: Vec<String> = requests.try_iter().collect();
    assert_eq!(requests.len(), 1, "it asks once");
    assert!(requests[0].contains("Bearer ralphy-cli"), "the fixed word");
    assert!(!requests[0].contains(token.trim()), "the token was sent");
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
