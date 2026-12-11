//! `ralphy tray` refuses a session with no desktop. The test gives the child an
//! SSH session and its own temp store, so no tray icon shows.

use std::process::Stdio;

/// `ralphy tray <args>` in an SSH session with its own temp store.
fn tray_over_ssh(args: &[&str]) -> std::process::Output {
    let store = tempfile::tempdir().expect("a temp store");
    crate::support::ralphy_command()
        .arg("tray")
        .args(args)
        .env("SSH_CONNECTION", "192.0.2.1 50000 192.0.2.2 22")
        .env("RALPHY_DAEMON_DIR", store.path())
        .env("RALPHY_USAGE_DIR", store.path().join("usage"))
        .env("RALPHY_EVENTS_DIR", store.path().join("events"))
        .stdin(Stdio::null())
        .output()
        .expect("spawn ralphy tray")
}

#[test]
fn no_window_is_hidden_from_help() {
    let help = tray_over_ssh(&["--help"]);
    let stdout = String::from_utf8_lossy(&help.stdout);
    assert_eq!(help.status.code(), Some(0), "{stdout}");
    assert!(!stdout.contains("--no-window"), "{stdout}");
    let restarted = tray_over_ssh(&["--no-window"]);
    let stderr = String::from_utf8_lossy(&restarted.stderr);
    assert_eq!(
        restarted.status.code(),
        Some(1),
        "parsed, then refused: {stderr}"
    );
    assert!(stderr.contains("ralphy daemon"), "{stderr}");
}

#[test]
fn tray_over_ssh_exits_1_and_names_ralphy_daemon() {
    let out = tray_over_ssh(&[]);
    let stderr = String::from_utf8_lossy(&out.stderr);
    assert_eq!(out.status.code(), Some(1), "{stderr}");
    assert!(stderr.contains("ralphy daemon"), "{stderr}");
}
