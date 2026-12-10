//! `ralphy daemon` listens on the port stored in its `daemon.toml`. Each test
//! starts real daemons, each with its own temp store and a free port found at
//! run time, and stops only the children it started, through their handles.

use std::io::Read;
use std::net::{Ipv4Addr, TcpListener};
use std::path::Path;
use std::process::{Child, ExitStatus, Stdio};
use std::time::{Duration, Instant};

const WAIT: Duration = Duration::from_secs(20);
const POLL: Duration = Duration::from_millis(100);

/// A `ralphy daemon` child, killed when the test lets go of it.
struct Daemon(Option<Child>);

impl Drop for Daemon {
    fn drop(&mut self) {
        if let Some(child) = self.0.take() {
            crate::support::release(child);
        }
    }
}

impl Daemon {
    /// Wait up to [`WAIT`] for the child to end; its status and stderr.
    fn exit(&mut self) -> Option<(ExitStatus, String)> {
        let child = self.0.as_mut().expect("the child is held until drop");
        let deadline = Instant::now() + WAIT;
        while Instant::now() < deadline {
            if let Some(status) = child.try_wait().expect("poll the daemon child") {
                let mut stderr = String::new();
                if let Some(mut pipe) = child.stderr.take() {
                    pipe.read_to_string(&mut stderr).expect("read stderr");
                }
                return Some((status, stderr));
            }
            std::thread::sleep(POLL);
        }
        None
    }
}

fn free_port() -> u16 {
    let listener = TcpListener::bind((Ipv4Addr::LOCALHOST, 0)).expect("bind a free port");
    listener.local_addr().expect("local addr").port()
}

fn store_port(store: &Path, port: u16) {
    std::fs::write(store.join("daemon.toml"), format!("port = {port}\n")).expect("write port");
}

fn start(store: &Path, args: &[&str]) -> Daemon {
    let child = crate::support::ralphy_command()
        .arg("daemon")
        .args(args)
        .env("RALPHY_DAEMON_DIR", store)
        .env("RALPHY_USAGE_DIR", store.join("usage"))
        .env("RALPHY_EVENTS_DIR", store.join("events"))
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::piped())
        .spawn()
        .expect("spawn ralphy daemon");
    Daemon(Some(child))
}

fn session_status(port: u16) -> Option<u16> {
    let agent: ureq::Agent = ureq::Agent::config_builder()
        .timeout_global(Some(Duration::from_secs(2)))
        .proxy(None)
        .http_status_as_error(false)
        .build()
        .into();
    let reply = agent
        .get(&format!("http://127.0.0.1:{port}/api/session"))
        .call();
    reply.ok().map(|r| r.status().as_u16())
}

/// Whether a daemon answers `GET /api/session` with 200 on `port` within [`WAIT`].
fn answers(port: u16) -> bool {
    let deadline = Instant::now() + WAIT;
    while Instant::now() < deadline {
        if session_status(port) == Some(200) {
            return true;
        }
        std::thread::sleep(POLL);
    }
    false
}

#[test]
fn two_daemons_listen_on_their_stored_ports() {
    let (a, b) = (tempfile::tempdir().unwrap(), tempfile::tempdir().unwrap());
    let (pa, pb) = (free_port(), free_port());
    store_port(a.path(), pa);
    store_port(b.path(), pb);
    let _da = start(a.path(), &[]);
    let _db = start(b.path(), &[]);
    assert!(answers(pa), "the first daemon answers on {pa}");
    assert!(answers(pb), "the second daemon answers on {pb}");
}

#[test]
fn the_port_flag_wins_over_the_stored_port() {
    let store = tempfile::tempdir().unwrap();
    let (stored, flag) = (free_port(), free_port());
    store_port(store.path(), stored);
    let _d = start(store.path(), &["--port", &flag.to_string()]);
    assert!(
        answers(flag),
        "the daemon answers on the flag's port {flag}"
    );
    assert_eq!(session_status(stored), None, "nothing listens on {stored}");
}

#[test]
fn a_taken_stored_port_stops_the_daemon() {
    let store = tempfile::tempdir().unwrap();
    let holder = TcpListener::bind((Ipv4Addr::LOCALHOST, 0)).expect("bind a free port");
    let port = holder.local_addr().expect("local addr").port();
    store_port(store.path(), port);
    let mut d = start(store.path(), &[]);
    let (status, stderr) = d.exit().expect("the daemon ends within 20 s");
    assert!(!status.success(), "stderr: {stderr}");
    assert!(stderr.contains(&format!("port {port}")), "stderr: {stderr}");
    assert!(stderr.contains("ralphy daemon install"), "stderr: {stderr}");
    assert!(!store.path().join("daemon.pid").exists(), "no daemon.pid");
}

#[test]
fn a_taken_stored_port_names_the_daemon_that_holds_it() {
    let (a, b) = (tempfile::tempdir().unwrap(), tempfile::tempdir().unwrap());
    let setup = crate::support::ralphy_command()
        .args(["daemon", "setup", "--name", "holder-b", "--avatar", "1"])
        .env("RALPHY_DAEMON_DIR", b.path())
        .stdin(Stdio::null())
        .output()
        .expect("spawn ralphy daemon setup");
    assert!(setup.status.success(), "setup of holder-b");
    let port = free_port();
    store_port(a.path(), port);
    let _holder = start(b.path(), &["--port", &port.to_string()]);
    assert!(answers(port), "holder-b answers on {port}");
    let mut d = start(a.path(), &[]);
    let (status, stderr) = d.exit().expect("the daemon ends within 20 s");
    assert!(!status.success(), "stderr: {stderr}");
    assert!(stderr.contains("holder-b"), "stderr: {stderr}");
}
