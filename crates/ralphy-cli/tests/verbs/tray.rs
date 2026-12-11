//! `ralphy tray` refuses a session with no desktop. The test gives the child an
//! SSH session and its own temp store, so no tray icon shows.

use std::process::Stdio;

#[test]
fn tray_over_ssh_exits_1_and_names_ralphy_daemon() {
    let store = tempfile::tempdir().expect("a temp store");
    let out = crate::support::ralphy_command()
        .arg("tray")
        .env("SSH_CONNECTION", "192.0.2.1 50000 192.0.2.2 22")
        .env("RALPHY_DAEMON_DIR", store.path())
        .env("RALPHY_USAGE_DIR", store.path().join("usage"))
        .env("RALPHY_EVENTS_DIR", store.path().join("events"))
        .stdin(Stdio::null())
        .output()
        .expect("spawn ralphy tray");
    let stderr = String::from_utf8_lossy(&out.stderr);
    assert_eq!(out.status.code(), Some(1), "{stderr}");
    assert!(stderr.contains("ralphy daemon"), "{stderr}");
}
