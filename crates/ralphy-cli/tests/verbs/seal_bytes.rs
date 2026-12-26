//! The command that a Ralphy in WSL runs on Windows (ADR-0109 D4 item 3), on the real binary: it
//! answers one question, and touches no store.

use std::io::Write;
use std::path::Path;
use std::process::{Output, Stdio};

const KEY: &[u8] = b"32 bytes that stand for the key.";

/// What the binary says to `question`, with a store at `store` that does not exist.
fn ask(store: &Path, question: &[u8]) -> Output {
    let mut child = crate::support::ralphy_command()
        .arg("seal-bytes")
        .env("RALPHY_DAEMON_DIR", store)
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .expect("ralphy starts");
    let mut stdin = child.stdin.take().expect("a stdin");
    stdin.write_all(question).expect("ralphy reads");
    drop(stdin);
    let output = child.wait_with_output().expect("ralphy ends");
    assert!(output.stderr.is_empty(), "{output:?}");
    assert!(!store.exists(), "the command made a store");
    output
}

#[test]
fn the_command_protects_and_opens_with_the_windows_account_only() {
    let root = tempfile::tempdir().expect("a folder");
    let store = root.path().join("store");
    let refused = ask(&store, b"no question");
    assert_eq!(refused.stdout, b"RALPHY-SEAL 1 refused request\n");
    assert_eq!(refused.status.code(), Some(1));

    let asked = ask(&store, &[b"RALPHY-SEAL 1 protect\n", KEY].concat());
    if cfg!(not(windows)) {
        assert_eq!(asked.stdout, b"RALPHY-SEAL 1 refused system\n");
        assert_eq!(asked.status.code(), Some(1));
        return;
    }
    assert!(asked.status.success());
    let protected = asked.stdout.strip_prefix(b"RALPHY-SEAL 1 ok\n");
    let protected = protected.expect("the protected bytes");
    let opened = ask(&store, &[b"RALPHY-SEAL 1 open\n", protected].concat());
    assert!(opened.status.success());
    assert_eq!(opened.stdout, [b"RALPHY-SEAL 1 ok\n", KEY].concat());
}
