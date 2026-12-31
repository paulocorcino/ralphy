use std::net::{IpAddr, Ipv4Addr, SocketAddr};
use std::sync::atomic::Ordering;

use anyhow::Result;

use super::*;
use crate::audit::Audit;
use crate::auth::{set_require_login_in, set_require_token_in, AuthState};
use crate::epoch::SessionEpoch;
use crate::sealed::{Scene, KEPT};
use crate::totp;

const LOOPBACK: IpAddr = IpAddr::V4(Ipv4Addr::LOCALHOST);
const NETWORK: IpAddr = IpAddr::V4(Ipv4Addr::new(100, 64, 0, 1));

/// A store in WSL with a token and an authenticator, that a new daemon finds.
fn new_daemon(scene: &Scene, login: bool, token: bool) -> (tempfile::TempDir, ToSeal) {
    scene.set_mode("");
    let seed = totp::Seed::from_bytes(b"12345678901234567890".to_vec());
    totp::save_seed_to(&seed, &totp::seed_path_in(&scene.store())).unwrap();
    let copy = scene.in_a_new_process();
    set_require_login_in(copy.path(), login).unwrap();
    set_require_token_in(copy.path(), token).unwrap();
    let again = ToSeal {
        store: copy.path().to_owned(),
        in_settings: Vec::new(),
        peer_stores: Vec::new(),
        late: Arc::default(),
    };
    (copy, again)
}

fn start(store: &Path, bind: IpAddr) -> Result<Arc<AuthState>> {
    let epoch = SessionEpoch::in_memory_detached();
    AuthState::boot_in(store, SocketAddr::new(bind, 7257), None, epoch, (&[], None))
}

#[test]
fn a_required_login_is_closed_until_windows_answers() {
    let scene = Scene::sealed();
    for (bind, login, token) in [
        (LOOPBACK, true, false),
        (LOOPBACK, false, true),
        (NETWORK, false, false),
    ] {
        let (store, again) = new_daemon(&scene, login, token);
        scene.set_mode("fail");
        let auth = start(store.path(), bind).unwrap();
        let bearer = Some("Bearer a token");
        assert_eq!(auth.policy().name(), "closed");
        assert!(!auth.policy().authorizes(bearer));
        assert!(!ask_once(&again, &auth));
        assert_eq!(auth.policy().name(), "closed");

        scene.set_mode("");
        assert!(ask_once(&again, &auth));
        assert_eq!(auth.policy().name(), "session");
        assert!(auth.policy().authorizes(bearer));
    }
}

/// The key is good again, and another fault keeps the login closed until its repair.
#[test]
fn a_closed_login_opens_after_another_fault_is_repaired() {
    let scene = Scene::sealed();
    let (store, again) = new_daemon(&scene, true, false);
    scene.set_mode("fail");
    let auth = start(store.path(), LOOPBACK).unwrap();
    scene.set_mode("");
    let seed = totp::seed_path_in(store.path());
    let good = std::fs::read(&seed).unwrap();
    std::fs::write(&seed, b"RALPHY-SEALED 1\n").unwrap();
    assert!(!ask_once(&again, &auth), "nobody would look again");
    assert_eq!(auth.policy().name(), "closed");
    std::fs::write(&seed, good).unwrap();
    assert!(ask_once(&again, &auth));
    assert_eq!(auth.policy().name(), "session");
}

/// With the first-run setup pending, the policy is open behind the setup gate.
#[test]
fn a_pending_setup_keeps_its_gate_when_the_key_opens() {
    let scene = Scene::sealed();
    let (store, again) = new_daemon(&scene, true, false);
    std::fs::remove_file(totp::seed_path_in(store.path())).unwrap();
    scene.set_mode("fail");
    let auth = start(store.path(), LOOPBACK).unwrap();
    assert_eq!(auth.policy().name(), "closed");
    scene.set_mode("");
    assert!(ask_once(&again, &auth));
    assert_eq!(auth.policy().name(), "localhost");
    assert!(auth.login_lacks_seed(), "the setup gate holds");
}

#[test]
fn a_token_of_the_environment_gives_way_to_the_one_that_opens() {
    let scene = Scene::sealed();
    let (store, again) = new_daemon(&scene, false, false);
    scene.set_mode("fail");
    let epoch = SessionEpoch::in_memory_detached();
    let at = SocketAddr::new(LOOPBACK, 7257);
    let given = Some("given".to_owned());
    let auth = AuthState::boot_in(store.path(), at, given, epoch, (&[], None)).unwrap();
    auth.set_token_from_env(Some("given"));
    assert_eq!(auth.token_now().as_deref(), Some("given"));
    scene.set_mode("");
    assert!(ask_once(&again, &auth));
    assert_eq!(auth.token_now().as_deref(), Some("a token"));
    assert!(auth.token_waits(), "Ralphy replaces its own token");
}

/// Only a failure that can pass keeps a daemon that nobody can sign in to.
#[test]
fn a_refused_key_still_ends_the_start() {
    let scene = Scene::sealed();
    let (store, _) = new_daemon(&scene, true, false);
    scene.set_mode("refuse other-account");
    let error = start(store.path(), LOOPBACK).unwrap_err().to_string();
    assert!(error.contains("Ralphy on Windows refused"), "{error}");
}

#[test]
fn the_secrets_work_again_with_no_restart() {
    let scene = Scene::sealed();
    let (store, again) = new_daemon(&scene, false, false);
    scene.set_mode("fail");
    let auth = start(store.path(), LOOPBACK).unwrap();
    let audit = Audit::in_dir(Some(store.path().to_owned()));
    assert_eq!(auth.policy().name(), "localhost");
    assert_eq!(auth.token_now(), None);
    assert!(audit.key(true).is_none());
    assert_eq!(KEPT.closed_in(store.path()).len(), 1);

    let mut announces = auth.token_changes();
    announces.mark_unchanged();
    scene.set_mode("");
    assert!(ask_once(&again, &auth));
    assert!(announces.has_changed().unwrap(), "the peers get the token");
    assert_eq!(auth.token_now().as_deref(), Some("a token"));
    assert!(audit.key(true).is_some());
    assert!(KEPT.closed_in(store.path()).is_empty(), "the request goes");
}

/// While an update can go back, only its own task seals.
#[test]
fn a_late_sealing_is_not_done_here_and_can_still_come_to_wait() {
    let scene = Scene::sealed();
    for late in [true, false] {
        let (store, again) = new_daemon(&scene, false, false);
        scene.set_mode("fail");
        let auth = start(store.path(), LOOPBACK).unwrap();
        again.late.store(late, Ordering::SeqCst);
        scene.set_mode("");
        assert_eq!(ask_once(&again, &auth), !late);
        assert_eq!(auth.token_now().as_deref(), Some("a token"));
        let sealed = store.path().join("sealing.json").exists();
        assert_eq!(sealed, !late);
        assert_eq!(
            ask_once(&again, &auth),
            !late,
            "the end needs the late sealing"
        );
    }
}
