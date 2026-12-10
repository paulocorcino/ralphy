//! `ralphy daemon` refuses to start when its login is required and no
//! authenticator is set up. The test stops only the child it started.

use std::io::Read;
use std::process::Stdio;
use std::time::{Duration, Instant};

const WAIT: Duration = Duration::from_secs(20);

#[test]
fn require_login_without_an_authenticator_refuses_to_start() {
    let store = tempfile::tempdir().unwrap();
    std::fs::write(store.path().join("daemon-require-login"), "").unwrap();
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
