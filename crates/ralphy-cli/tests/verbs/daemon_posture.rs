//! `ralphy daemon` refuses to start when its login is required, no
//! authenticator is set up and the first-run setup is done; while the setup
//! is pending it starts, so the browser setup can arm the login. Each test
//! stops only the child it started.

use std::io::Read;
use std::net::{Ipv4Addr, TcpListener};
use std::process::Stdio;
use std::time::{Duration, Instant};

use ralphy_daemon::setup;

const WAIT: Duration = Duration::from_secs(20);

#[test]
fn require_login_with_a_pending_setup_starts() {
    let store = tempfile::tempdir().unwrap();
    std::fs::write(store.path().join("daemon-require-login"), "").unwrap();
    let port = TcpListener::bind((Ipv4Addr::LOCALHOST, 0))
        .unwrap()
        .local_addr()
        .unwrap()
        .port();
    let child = crate::support::ralphy_command()
        .args(["daemon", "--port", &port.to_string()])
        .env("RALPHY_DAEMON_DIR", store.path())
        .env("RALPHY_USAGE_DIR", store.path().join("usage"))
        .env("RALPHY_EVENTS_DIR", store.path().join("events"))
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .spawn()
        .expect("spawn ralphy daemon");
    let guard = Released(Some(child));
    let deadline = Instant::now() + WAIT;
    let mut answered = false;
    while !answered && Instant::now() < deadline {
        answered = session_answers(port);
        std::thread::sleep(Duration::from_millis(100));
    }
    drop(guard);
    assert!(answered, "the daemon answers GET /api/session on {port}");
}

/// A daemon child that is stopped through its handle when the test lets go.
struct Released(Option<std::process::Child>);

impl Drop for Released {
    fn drop(&mut self) {
        if let Some(child) = self.0.take() {
            crate::support::release(child);
        }
    }
}

fn session_answers(port: u16) -> bool {
    let agent: ureq::Agent = ureq::Agent::config_builder()
        .timeout_global(Some(Duration::from_secs(2)))
        .proxy(None)
        .build()
        .into();
    agent
        .get(&format!("http://127.0.0.1:{port}/api/session"))
        .call()
        .is_ok()
}

#[test]
fn require_login_without_an_authenticator_refuses_to_start() {
    let store = tempfile::tempdir().unwrap();
    std::fs::write(store.path().join("daemon-require-login"), "").unwrap();
    setup::first_start(store.path(), "host").unwrap();
    setup::finish(store.path()).unwrap();
    let mut child = crate::support::ralphy_command()
        .args(["daemon", "--port", "0"])
        .env("RALPHY_DAEMON_DIR", store.path())
        .env("RALPHY_USAGE_DIR", store.path().join("usage"))
        .env("RALPHY_EVENTS_DIR", store.path().join("events"))
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::piped())
        .spawn()
        .expect("spawn ralphy daemon");
    let deadline = Instant::now() + WAIT;
    let status = loop {
        if let Some(status) = child.try_wait().expect("poll the daemon child") {
            break Some(status);
        }
        if Instant::now() >= deadline {
            break None;
        }
        std::thread::sleep(Duration::from_millis(100));
    };
    let Some(status) = status else {
        crate::support::release(child);
        panic!("the daemon still runs after {WAIT:?}");
    };
    let mut stderr = String::new();
    child
        .stderr
        .take()
        .expect("stderr is piped")
        .read_to_string(&mut stderr)
        .expect("read stderr");
    assert!(!status.success(), "stderr: {stderr}");
    assert!(stderr.contains("ralphy daemon setup"), "stderr: {stderr}");
    assert!(!store.path().join("daemon.pid").exists(), "no daemon.pid");
}
