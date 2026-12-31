use super::super::tests::state_for;
use super::super::{set_require_login_in, set_require_token_in};
use super::*;
use crate::sealed::{Scene, Secret};

const LOOPBACK: IpAddr = IpAddr::V4(std::net::Ipv4Addr::LOCALHOST);
const NETWORK: IpAddr = IpAddr::V4(std::net::Ipv4Addr::new(100, 64, 0, 1));
/// A sealed file in a store with no store key: it does not open.
const SEALED: &[u8] = b"RALPHY-SEALED 1\n";

/// A store with every login secret, and a login or a token required as asked.
fn store(login: bool, token: bool) -> tempfile::TempDir {
    let store = tempfile::tempdir().unwrap();
    let dir = store.path();
    crate::auth::save_token_to("token", &token_path_in(dir)).unwrap();
    let seed = totp::Seed::from_bytes(b"12345678901234567890".to_vec());
    totp::save_seed_to(&seed, &totp::seed_path_in(dir)).unwrap();
    let password = "pbkdf2-sha1$1000$AAECAwQFBgcICQoLDA0ODw==$6B0hciaYg4l87UsflqI6RBPhbhE=";
    std::fs::write(password::password_path_in(dir), password).unwrap();
    set_require_login_in(dir, login).unwrap();
    set_require_token_in(dir, token).unwrap();
    store
}

/// Read as absent, a seed opens the login on loopback and leaves a network bind with the token
/// alone.
#[test]
fn a_seed_that_does_not_open_keeps_the_login() {
    for (bind, login, token) in [
        (LOOPBACK, true, false),
        (LOOPBACK, false, true),
        (NETWORK, false, false),
    ] {
        for secret in [Secret::TotpSeed, Secret::DaemonToken, Secret::PasswordHash] {
            let store = store(login, token);
            let state = state_for(bind, 7257, &[]);
            state.rebuild_in(store.path()).unwrap();
            assert_eq!(state.policy().name(), "session");

            let path = secret.path_in(store.path());
            std::fs::write(&path, SEALED).unwrap();
            // At the start this error stops the daemon.
            let error = state.rebuild_in(store.path()).unwrap_err().to_string();
            let start = format!("The {secret} does not open: the store key is missing. ");
            assert!(error.starts_with(&start), "{error}");
            assert!(error.contains("put the file store-key back"), "{error}");
            assert_eq!(state.policy().name(), "session", "{secret} on {bind}");
            assert!(!state.login_lacks_seed());
            assert_eq!(std::fs::read(&path).unwrap(), SEALED);
        }
    }
}

/// The page asks before a change what follows it. A store that does not read counts as the
/// answer that warns: the browser is shut out, and the login stays on.
#[test]
fn the_login_off_is_told_before_the_change() {
    use LoginKeeper::{AccessToken, PublicName};
    // (bind, token required, public name, password does not open, shut out, kept by)
    for (bind, token, named, sealed, shut_out, kept_by) in [
        (LOOPBACK, false, false, false, false, None),
        (LOOPBACK, true, false, false, true, Some(AccessToken)),
        (LOOPBACK, false, true, false, false, Some(PublicName)),
        (LOOPBACK, false, false, true, false, None),
        (NETWORK, false, false, false, true, Some(AccessToken)),
        (NETWORK, false, false, true, true, Some(AccessToken)),
    ] {
        let store = store(true, token);
        let dir = store.path();
        if named {
            let names = ["ralphy.example.com".to_owned()];
            crate::listen::store_public_names(&dir.join("daemon.toml"), &names).unwrap();
        }
        if sealed {
            std::fs::write(password::password_path_in(dir), SEALED).unwrap();
        }
        let state = state_for(bind, 7257, &[]);
        let row = format!("{bind} token={token} named={named} sealed={sealed}");
        assert_eq!(state.app_removal_locks_out(dir), shut_out, "{row}");
        assert_eq!(state.login_kept_by(dir), kept_by, "{row}");
    }
}

/// A seed deleted under a running daemon does not open the login (#1521).
#[test]
fn a_seed_that_is_gone_keeps_the_login() {
    for bind in [LOOPBACK, NETWORK] {
        let store = store(true, false);
        crate::setup::finish(store.path()).unwrap();
        let state = state_for(bind, 7257, &[]);
        state.rebuild_in(store.path()).unwrap();
        std::fs::remove_file(totp::seed_path_in(store.path())).unwrap();
        let error = state.rebuild_in(store.path()).unwrap_err().to_string();
        assert!(error.contains("`ralphy daemon setup`"), "{error}");
        assert_eq!(state.policy().name(), "session", "{bind}");
    }
}

#[test]
fn a_login_secret_that_no_policy_needs_does_not_stop_the_start() {
    let store = store(false, false);
    for secret in [Secret::TotpSeed, Secret::DaemonToken, Secret::PasswordHash] {
        std::fs::write(secret.path_in(store.path()), SEALED).unwrap();
    }
    let state = state_for(LOOPBACK, 7257, &[]);
    state.rebuild_in(store.path()).unwrap();
    assert_eq!(state.policy().name(), "localhost");
}

#[test]
fn a_needed_token_is_absent_at_the_start_only_while_it_waits() {
    let scene = Scene::sealed();
    let at_start = |mode| {
        let copy = scene.in_a_new_process();
        scene.set_mode(mode);
        let read = load_token_from(&token_path_in(copy.path()));
        absent_while_it_waits(login_secret(true, read))
    };
    assert_eq!(at_start("").unwrap().as_deref(), Some("a token"));
    assert_eq!(at_start("fail").unwrap(), None);
    at_start("refuse other-account").unwrap_err();
}
