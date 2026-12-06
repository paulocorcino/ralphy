//! The hidden `ralphy daemon shell-env` command.
#![expect(
    clippy::tests_outside_test_module,
    reason = "an integration test crate is the test module"
)]

use std::process::Command;

fn ralphy(args: &[&str]) -> String {
    let out = Command::new(env!("CARGO_BIN_EXE_ralphy"))
        .args(args)
        .output()
        .expect("run ralphy");
    assert!(out.status.success(), "ralphy {args:?} failed: {out:?}");
    String::from_utf8(out.stdout).expect("the output is text")
}

#[test]
fn the_hidden_command_prints_the_markers() {
    let out = ralphy(&["daemon", "shell-env"]);
    assert!(out.lines().any(|l| l == "RALPHY_SHELL_ENV_BEGIN"));
    assert!(out.lines().any(|l| l == "RALPHY_SHELL_ENV_END"));
    assert!(!ralphy(&["daemon", "--help"]).contains("shell-env"));
}
