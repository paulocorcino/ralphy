//! The number of a replacement decides which old cookie a timer erases.

use super::*;
use crate::cookie::LoginId;
use crate::{epoch, sealed, totp};

/// A store that an older version left with the login on, after the first sealing.
fn sealed_store() -> tempfile::TempDir {
    let store = tempfile::tempdir().unwrap();
    let dir = store.path();
    save_token_to("the-token-of-an-older-version", &token_path_in(dir)).unwrap();
    totp::save_seed_to(&totp::generate_seed(), &totp::seed_path_in(dir)).unwrap();
    set_require_login_in(dir, true).unwrap();
    assert!(sealed::first_sealing(dir, &[]).closed.is_empty());
    store
}

fn has_old_cookie(state: &AuthState) -> bool {
    state.token.old_cookie.lock().unwrap().is_some()
}

#[test]
fn an_earlier_timer_does_not_erase_the_cookie_of_a_later_replacement() {
    let store = sealed_store();
    let addr = SocketAddr::from(([127, 0, 0, 1], 7257));
    let epoch = epoch::SessionEpoch::in_memory_detached();
    let state = AuthState::boot_in(store.path(), addr, None, epoch, (&[], None)).unwrap();
    let login = LoginId::mint();

    let first = state
        .token_turn()
        .unwrap()
        .put_in_use("t2".into(), login, 0);
    save_token_to("t2", &token_path_in(store.path())).unwrap();
    state.token.waits.store(true, Ordering::Relaxed);
    let second = state
        .token_turn()
        .unwrap()
        .put_in_use("t3".into(), login, 0);
    assert_ne!(first, second);

    state.forget_old_cookie(first);
    assert!(
        has_old_cookie(&state),
        "the later replacement keeps its cookie"
    );
    state.forget_old_cookie(second);
    assert!(!has_old_cookie(&state));
}
