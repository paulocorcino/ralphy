//! The way out of a store whose secrets do not open, on a daemon that requires a login
//! (ADR-0109 D5): each start of the real binary names one secret and its action, and no start
//! answers a stranger as the operator.

use std::io::Write;
use std::path::Path;
use std::process::Stdio;

use ralphy_daemon::{auth, identity, password, release, totp};

use crate::daemon_first_start::{get, start, LISTENING};

/// A store that requires the login and whose setup is done, with a seed and no token.
fn store_with_a_login() -> tempfile::TempDir {
    let root = tempfile::tempdir().expect("a scratch store");
    let store = root.path();
    release::set_watch_disabled_in(store, true).expect("turning the release watch off");
    identity::baptize(
        &store.join("daemon.toml"),
        "sealed".to_owned(),
        "🦊".to_owned(),
    )
    .expect("an identity");
    auth::set_require_login_in(store, true).expect("the login");
    totp::ensure_seed_at(&totp::seed_path_in(store)).expect("the seed");
    root
}

/// Starts the daemon of `store`, which must run and ask a stranger for the login.
fn asks_for_the_login(store: &Path) {
    let daemon = start(store);
    let port = daemon.port().expect(LISTENING);
    let (status, body) = get(port, "/api/repos");
    let (_, session) = get(port, "/api/session");
    let output = daemon.release();
    assert_eq!((status, body.as_str()), (401, "login required"), "{output}");
    assert!(session.contains(r#""authed":false"#), "{session}");
}

/// The start of `store` is refused, and says `name` alone does not open and then `action`.
fn refuses(store: &Path, name: &str, action: &str) {
    let output = start(store).refusal();
    let refused = format!("The {name} does not open: ");
    assert!(output.contains(&refused), "no {refused:?} in: {output}");
    let (before, advice) = output.split_once(&refused).unwrap_or_default();
    assert!(advice.contains(action), "{output}");
    assert!(!before.contains(" does not open: "), "{output}");
    assert!(!advice.contains(" does not open: The"), "{output}");
}

fn delete(store: &Path, name: &str) {
    std::fs::remove_file(store.join(name)).expect("deleting a file of the store");
}

/// `ralphy daemon setup` with the suggested name, the first avatar, no code and no password.
fn set_up_again(store: &Path) {
    let mut child = crate::support::ralphy_command()
        .args(["daemon", "setup"])
        .env("RALPHY_DAEMON_DIR", store)
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .expect("spawn ralphy daemon setup");
    let mut input = child.stdin.take().expect("stdin is piped");
    input.write_all(b"\n1\n\n\n").expect("the answers");
    drop(input);
    let out = child.wait_with_output().expect("the setup ends");
    let errors = String::from_utf8_lossy(&out.stderr);
    assert!(out.status.success(), "{errors}");
}

#[test]
fn a_required_login_has_a_way_out_of_a_store_key_that_does_not_open() {
    let root = store_with_a_login();
    let store = root.path();
    auth::ensure_token_at(&auth::token_path_in(store)).expect("the token");
    let hash = password::Hash::hash_password("a password");
    password::save_to(&hash, &password::password_path_in(store)).expect("the password");
    asks_for_the_login(store);

    std::fs::write(
        store.join("store-key"),
        b"RALPHY-STORE-KEY 1 dpapi\n12345678not what DPAPI made",
    )
    .expect("a store key that no account opens");
    let files = "move the files store-key and sealing.json";
    refuses(store, "daemon token", files);
    let other = tempfile::tempdir().expect("another folder");
    for name in ["store-key", "sealing.json"] {
        std::fs::rename(store.join(name), other.path().join(name)).expect("the file moves");
    }

    let again = "delete the file daemon-token in the Ralphy store, and start it again";
    refuses(store, "daemon token", again);
    delete(store, "daemon-token");

    let setup = "delete the file daemon-totp in the Ralphy store, run `ralphy daemon setup`";
    refuses(store, "authenticator seed", setup);
    delete(store, "daemon-totp");
    // An operator who forgets the setup gets no open daemon.
    let output = start(store).refusal();
    assert!(output.contains("run `ralphy daemon setup`"), "{output}");
    set_up_again(store);

    let again = "delete the file daemon-password in the Ralphy store, start it again";
    refuses(store, "login password", again);
    delete(store, "daemon-password");

    asks_for_the_login(store);
}

/// The action of a daemon token that does not open is to delete it.
#[test]
fn a_required_login_with_no_token_never_serves_a_stranger() {
    let root = store_with_a_login();
    asks_for_the_login(root.path());
    delete(root.path(), "daemon-token");
    asks_for_the_login(root.path());
}
