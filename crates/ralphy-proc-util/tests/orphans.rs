//! A subreaper removes the ended orphans of its consoles and keeps the exit
//! codes of its own children, in a real helper process that stands in for the daemon.
#![cfg(target_os = "linux")]
#![expect(
    clippy::tests_outside_test_module,
    reason = "an integration test crate is the test module"
)]

use std::process::Command;

/// What the helper printed for `case`.
fn daemon(case: &str) -> String {
    let out = Command::new(env!("CARGO_BIN_EXE_orphans_test_child"))
        .args(["daemon", case])
        .output()
        .expect("the helper runs");
    String::from_utf8(out.stdout).expect("plain text")
}

#[test]
fn an_ended_orphan_is_removed_while_its_console_is_open_and_after_its_close() {
    assert_eq!(
        daemon("orphans"),
        "ended while open: true\nstill runs: true\nended by the close: true\n"
    );
}

#[test]
fn an_orphan_that_leads_a_session_is_removed_when_it_was_seen_in_its_console() {
    assert_eq!(daemon("detached"), "detached: true\n");
}

#[test]
fn the_exit_code_of_an_own_child_is_never_taken() {
    assert_eq!(
        daemon("own"),
        "both ended: true\norphan: true\nplain: Some(7)\nleads a session: Some(7)\n"
    );
}
