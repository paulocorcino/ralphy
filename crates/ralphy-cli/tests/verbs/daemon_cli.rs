//! `ralphy daemon setup --name --avatar` and `ralphy daemon require-token`: the
//! store verbs a remote shell runs over SSH, where nobody answers a prompt. Each
//! test points `RALPHY_DAEMON_DIR` at its own temp store on the CHILD only.

use std::path::Path;
use std::process::{Output, Stdio};

fn daemon(store: &Path, args: &[&str]) -> Output {
    crate::support::ralphy_command()
        .arg("daemon")
        .args(args)
        .env("RALPHY_DAEMON_DIR", store)
        .stdin(Stdio::null())
        .output()
        .expect("spawn ralphy")
}

fn text(bytes: &[u8]) -> String {
    String::from_utf8_lossy(bytes).into_owned()
}

#[test]
fn setup_with_flags_needs_no_stdin_and_prints_no_secret() {
    let store = tempfile::tempdir().unwrap();
    let out = daemon(store.path(), &["setup", "--name", "anvil", "--avatar", "1"]);
    let stdout = text(&out.stdout);
    assert!(
        out.status.success(),
        "stdout: {stdout}\nstderr: {}",
        text(&out.stderr)
    );

    let toml = std::fs::read_to_string(store.path().join("daemon.toml")).unwrap();
    assert!(toml.contains("name = \"anvil\""), "daemon.toml: {toml}");
    assert!(toml.contains("avatar = "), "daemon.toml: {toml}");
    for secret in ["otpauth", "secret", "access token"] {
        assert!(
            !stdout.contains(secret),
            "setup with flags must print no {secret:?}: {stdout}"
        );
    }
    assert!(
        !store.path().join("daemon-totp").exists(),
        "setup with flags enrols no sign-in code"
    );
    assert!(
        !store.path().join("daemon-token").exists(),
        "setup with flags mints no access token"
    );
}

/// A store whose first-run setup is pending, with its code in place.
fn pending_store() -> tempfile::TempDir {
    let store = tempfile::tempdir().expect("a temp store");
    ralphy_daemon::setup::first_start(store.path(), "testhost").expect("the first start");
    assert!(store.path().join("setup-code").exists());
    store
}

#[test]
fn the_interactive_setup_ends_a_pending_setup() {
    use std::io::Write;
    let store = pending_store();
    let mut child = crate::support::ralphy_command()
        .args(["daemon", "setup"])
        .env("RALPHY_DAEMON_DIR", store.path())
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .expect("spawn ralphy");
    // name, avatar, authenticator code (skip), password (skip)
    child
        .stdin
        .take()
        .expect("piped stdin")
        .write_all(b"anvil\n1\n\n\n")
        .expect("write the script");
    let out = child.wait_with_output().expect("wait for ralphy");
    assert!(
        out.status.success(),
        "stdout: {}\nstderr: {}",
        text(&out.stdout),
        text(&out.stderr)
    );
    let state = ralphy_daemon::setup::read_state(store.path()).expect("the setup state");
    assert!(state.is_done());
    let on_disk = std::fs::read_to_string(store.path().join("setup.toml")).expect("setup.toml");
    assert!(on_disk.contains("done"), "setup.toml: {on_disk}");
    assert!(!store.path().join("setup-code").exists());
}

#[test]
fn setup_with_flags_leaves_the_setup_state() {
    let store = pending_store();
    let out = daemon(store.path(), &["setup", "--name", "anvil", "--avatar", "1"]);
    assert!(out.status.success(), "stderr: {}", text(&out.stderr));
    let state = ralphy_daemon::setup::read_state(store.path()).expect("the setup state");
    assert!(!state.is_done());
    assert!(store.path().join("setup-code").exists());
}

#[test]
fn setup_with_flags_refuses_a_reserved_name() {
    let store = tempfile::tempdir().unwrap();
    let out = daemon(store.path(), &["setup", "--name", "run", "--avatar", "1"]);
    assert!(!out.status.success(), "a reserved name must fail");
    let stderr = text(&out.stderr);
    assert!(stderr.contains("reserved"), "stderr: {stderr}");
    assert!(
        !store.path().join("daemon.toml").exists(),
        "a refused name writes no identity"
    );
}

#[test]
fn require_token_on_then_off() {
    let store = tempfile::tempdir().unwrap();
    let marker = store.path().join("daemon-require-token");
    let token_file = store.path().join("daemon-token");

    let on = daemon(store.path(), &["require-token", "on"]);
    let stdout = text(&on.stdout);
    assert!(on.status.success(), "stderr: {}", text(&on.stderr));
    assert!(marker.exists(), "`on` writes the marker");
    let token = std::fs::read_to_string(&token_file).expect("`on` creates the access token");
    let token = token.trim();
    assert_ne!(token, "");
    assert!(
        !stdout.contains(token),
        "the token is never printed: {stdout}"
    );
    assert!(stdout.contains("ralphy daemon restart"), "stdout: {stdout}");

    let again = daemon(store.path(), &["require-token", "on"]);
    let stdout = text(&again.stdout);
    assert!(again.status.success(), "stderr: {}", text(&again.stderr));
    assert!(stdout.contains("already set"), "stdout: {stdout}");
    assert!(!stdout.contains(token), "stdout: {stdout}");

    let off = daemon(store.path(), &["require-token", "off"]);
    assert!(off.status.success(), "stderr: {}", text(&off.stderr));
    assert!(!marker.exists(), "`off` removes the marker");
    assert!(token_file.exists(), "`off` keeps the access token");
}

fn json(out: &Output) -> serde_json::Value {
    assert!(out.status.success(), "stderr: {}", text(&out.stderr));
    serde_json::from_slice(&out.stdout).expect("describe prints one JSON object")
}

#[test]
fn describe_prints_the_pairing_facts() {
    let store = tempfile::tempdir().unwrap();
    let setup = daemon(store.path(), &["setup", "--name", "anvil", "--avatar", "1"]);
    assert!(setup.status.success(), "stderr: {}", text(&setup.stderr));
    let on = daemon(store.path(), &["require-token", "on"]);
    assert!(on.status.success(), "stderr: {}", text(&on.stderr));
    let token = std::fs::read_to_string(store.path().join("daemon-token")).unwrap();

    let d = json(&daemon(store.path(), &["describe", "--with-token"]));
    assert_eq!(d["name"], "anvil", "{d}");
    assert_eq!(d["require_token"], true, "{d}");
    assert_eq!(
        d["protocol_version"],
        ralphy_daemon::peer::PEER_PROTOCOL_VERSION,
        "{d}"
    );
    assert_eq!(d["port"], 7257, "{d}");
    assert!(d.get("socket").is_none(), "no daemon, no socket: {d}");
    assert_eq!(d["token"], token.trim(), "{d}");
    assert!(
        d["daemon_id"].as_str().is_some_and(|s| !s.is_empty()),
        "{d}"
    );

    let d = json(&daemon(store.path(), &["describe"]));
    assert!(
        d.get("token").is_none(),
        "no token without --with-token: {d}"
    );
}

#[test]
fn rotate_token_changes_the_token() {
    let store = tempfile::tempdir().unwrap();
    let token_file = store.path().join("daemon-token");
    let on = daemon(store.path(), &["require-token", "on"]);
    assert!(on.status.success(), "stderr: {}", text(&on.stderr));
    let before = std::fs::read_to_string(&token_file).unwrap();

    let out = daemon(store.path(), &["rotate-token"]);
    let stdout = text(&out.stdout);
    assert!(out.status.success(), "stderr: {}", text(&out.stderr));
    let after = std::fs::read_to_string(&token_file).unwrap();
    assert_ne!(before.trim(), after.trim());
    assert_ne!(after.trim(), "");
    assert!(
        !stdout.contains(after.trim()),
        "the token is never printed: {stdout}"
    );
    assert!(stdout.contains("ralphy daemon restart"), "stdout: {stdout}");
}

#[test]
fn describe_reports_the_stored_port() {
    let store = tempfile::tempdir().unwrap();
    let setup = daemon(store.path(), &["setup", "--name", "anvil", "--avatar", "1"]);
    assert!(setup.status.success(), "stderr: {}", text(&setup.stderr));
    let toml = store.path().join("daemon.toml");
    let mut body = std::fs::read_to_string(&toml).unwrap();
    body.push_str("port = 7263\n");
    std::fs::write(&toml, body).unwrap();

    let d = json(&daemon(store.path(), &["describe"]));
    assert_eq!(d["port"], 7263, "{d}");
}
