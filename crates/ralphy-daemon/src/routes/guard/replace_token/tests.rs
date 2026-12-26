use std::net::SocketAddr;
use std::path::Path;

use axum::body::Body;
use axum::http::Request;
use tower::ServiceExt;

use super::*;
use crate::cookie::{self, Claims, SessionKind};
use crate::routes::remint_token_at;
use crate::{auth, epoch, sealed, totp};

const TOKEN: &str = "the-token-of-an-older-version";

/// A store that an older version left with the login on, after the first sealing.
fn sealed_store() -> tempfile::TempDir {
    let store = tempfile::tempdir().unwrap();
    let dir = store.path();
    auth::save_token_to(TOKEN, &auth::token_path_in(dir)).unwrap();
    totp::save_seed_to(&totp::generate_seed(), &totp::seed_path_in(dir)).unwrap();
    auth::set_require_login_in(dir, true).unwrap();
    let first = sealed::first_sealing(dir, &[]);
    assert!(first.closed.is_empty(), "{first:?}");
    store
}

fn start(store: &Path) -> Arc<AuthState> {
    let addr = SocketAddr::from(([127, 0, 0, 1], 7257));
    let epoch = epoch::SessionEpoch::in_memory_detached();
    AuthState::boot_in(store, addr, None, epoch, (&[], None)).unwrap()
}

fn token_on_disk(store: &Path) -> String {
    let token = auth::load_token_from(&auth::token_path_in(store)).unwrap();
    token.expect("a token")
}

/// The `Cookie` header of `login`, signed by the token of the older version.
fn old_cookie(login: LoginId) -> String {
    let now = now_unix();
    let claims = Claims {
        iat: now,
        exp: now + 600,
        kind: SessionKind::Standard,
        login,
    };
    let value = cookie::sign(TOKEN, 0, &claims);
    format!("{}={value}", cookie::COOKIE_NAME)
}

#[test]
fn a_socket_upgrade_starts_no_replacement() {
    let store = sealed_store();
    let state = start(store.path());
    let mut headers = HeaderMap::new();
    assert!(starts_with(&state, &headers));
    headers.insert(
        header::UPGRADE,
        header::HeaderValue::from_static("websocket"),
    );
    assert!(!starts_with(&state, &headers));
}

#[test]
fn the_old_cookie_works_for_60_seconds() {
    let store = sealed_store();
    let state = start(store.path());
    let login = LoginId::mint();
    let cookie = old_cookie(login);
    let before = now_unix();
    let number = replace(&state, login).expect("replaced");
    let after = now_unix();

    let login_at = |now| state.cookie_login(Some(&cookie), now);
    assert_eq!(login_at(before + 59), Some(login));
    assert_eq!(login_at(after + 60), None);
    state.forget_old_cookie(number);
    assert_eq!(login_at(before), None, "the old token stays in memory");
}

/// The timer erases the old cookie when its 60 seconds are over, on the clock of the runtime.
#[tokio::test(start_paused = true)]
async fn the_timer_erases_the_old_cookie() {
    let store = sealed_store();
    let state = start(store.path());
    let login = LoginId::mint();
    let cookie = old_cookie(login);
    let number = replace(&state, login).expect("replaced");
    let login_now = || state.cookie_login(Some(&cookie), now_unix());
    assert_eq!(login_now(), Some(login));

    let timer = tokio::spawn(forget_when_over(Arc::clone(&state), number));
    tokio::time::advance(Duration::from_secs(OLD_COOKIE_SECS - 1)).await;
    assert_eq!(login_now(), Some(login), "erased before its time");
    timer.await.expect("the timer ends");
    assert_eq!(login_now(), None, "the old token stays in memory");
}

/// The token of the store is Ralphy's own when the policy uses it, whatever the environment
/// gave, and the first announcement carries it.
#[test]
fn a_token_from_the_environment_that_the_policy_does_not_use_is_not_in_use() {
    let store = sealed_store();
    let addr = SocketAddr::from(([127, 0, 0, 1], 7257));
    let epoch = epoch::SessionEpoch::in_memory_detached();
    let given = "a-token-the-operator-gave";
    let token = Some(given.to_owned());
    let state = AuthState::boot_in(store.path(), addr, token, epoch, (&[], None)).unwrap();
    state.set_token_from_env(Some(given));
    assert_eq!(state.token_now().as_deref(), Some(TOKEN));
    assert!(replace(&state, LoginId::mint()).is_some());
    assert_eq!(state.token_now(), Some(token_on_disk(store.path())));
}

#[test]
fn a_revoked_login_loses_its_old_cookie() {
    let store = sealed_store();
    let state = start(store.path());
    let login = LoginId::mint();
    assert!(replace(&state, login).is_some());
    state.revoke_login(login, now_unix()).unwrap();
    assert_eq!(
        state.cookie_login(Some(&old_cookie(login)), now_unix()),
        None
    );
}

#[test]
fn a_token_from_the_environment_is_not_replaced() {
    let store = sealed_store();
    let state = start(store.path());
    state.set_token_from_env(Some(TOKEN));
    assert!(replace(&state, LoginId::mint()).is_none());
    // A change in the security dialog reads the store again.
    state.rebuild_in(store.path()).unwrap();
    assert!(replace(&state, LoginId::mint()).is_none());
    assert_eq!(token_on_disk(store.path()), TOKEN);
}

/// A daemon that already runs with a token that is not in its store has the one of someone else.
#[test]
fn a_token_that_is_not_in_the_store_is_not_replaced() {
    let store = sealed_store();
    let state = start(store.path());
    auth::save_token_to("another token", &auth::token_path_in(store.path())).unwrap();
    assert!(replace(&state, LoginId::mint()).is_none());
    assert_eq!(token_on_disk(store.path()), "another token");
}

#[test]
fn the_token_is_replaced_once_per_store() {
    let store = sealed_store();
    assert!(replace(&start(store.path()), LoginId::mint()).is_some());
    assert!(!start(store.path()).token_waits(), "the next start");
}

#[test]
fn a_new_token_from_the_dialog_is_the_replacement() {
    let store = sealed_store();
    let state = start(store.path());
    remint_token_at(store.path()).unwrap();
    state.rebuild_in(store.path()).unwrap();
    assert!(!state.token_waits());
}

/// The token of the start stays the one to fall back to when the file is gone, unless Ralphy
/// replaced it.
#[test]
fn the_old_token_does_not_come_back() {
    let store = sealed_store();
    let addr = SocketAddr::from(([127, 0, 0, 1], 7257));
    let epoch = epoch::SessionEpoch::in_memory_detached();
    let token = Some(TOKEN.to_owned());
    let state = AuthState::boot_in(store.path(), addr, token, epoch, (&[], None)).unwrap();
    assert!(replace(&state, LoginId::mint()).is_some());
    let new = token_on_disk(store.path());
    std::fs::remove_file(auth::token_path_in(store.path())).unwrap();
    state.rebuild_in(store.path()).unwrap();
    assert_eq!(state.token_now(), Some(new));
}

/// A reply that comes after the one with the new cookie must not put the old one back.
#[tokio::test]
async fn a_request_that_ran_during_the_replacement_gets_the_new_cookie() {
    let store = sealed_store();
    let state = start(store.path());
    let login = LoginId::mint();
    let replacing = Arc::clone(&state);
    let handler = move || std::future::ready(replace(&replacing, login).is_some().to_string());
    let guard = axum::middleware::from_fn_with_state(state, super::super::require_auth);
    let app = axum::Router::new()
        .route("/api/slow", axum::routing::get(handler))
        .layer(guard);
    let request = Request::builder()
        .uri("/api/slow")
        .header(header::UPGRADE, "websocket")
        .header(header::COOKIE, old_cookie(login))
        .body(Body::empty())
        .unwrap();
    let reply = app.oneshot(request).await.unwrap();
    let new_cookie = reply.headers().get(header::SET_COOKIE).expect("a cookie");
    let sent = new_cookie.to_str().unwrap().split(';').next();
    let value = cookie::from_cookie_header(cookie::COOKIE_NAME, sent).unwrap();
    let new = token_on_disk(store.path());
    let claims = cookie::verify_claims(&new, 0, &value, now_unix()).expect("a new cookie");
    assert_eq!(claims.login, login);
}
