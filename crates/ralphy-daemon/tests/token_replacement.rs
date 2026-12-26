//! The replacement of the daemon token after the first sealing, as a browser sees it
//! (ADR-0109 D6).
//!
//! `RALPHY_DAEMON_DIR` is process-global: nextest runs each test in its own process.
#![expect(
    clippy::tests_outside_test_module,
    reason = "an integration test crate is the test module"
)]
#![expect(
    clippy::disallowed_methods,
    reason = "nextest runs each test in its own process, so a test may change its environment"
)]

use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::time::{Instant, SystemTime, UNIX_EPOCH};

use axum::body::Body;
use axum::http::{header, Request, StatusCode};
use axum::response::Response;
use axum::Router;
use http_body_util::BodyExt;
use ralphy_daemon::cookie::{self, Claims, LoginId, SessionKind};
use ralphy_daemon::epoch::SessionEpoch;
use ralphy_daemon::{auth, router, sealed, totp, StorePaths};
use tower::ServiceExt;

const TOKEN: &str = "the-token-of-an-older-version";

/// A daemon that started on the store of an older version, with the login on.
struct Daemon {
    store: tempfile::TempDir,
    app: Router,
    _stop: tokio::sync::watch::Sender<bool>,
}

impl Daemon {
    fn start() -> Daemon {
        let store = tempfile::tempdir().expect("a store");
        let dir = store.path();
        std::env::set_var("RALPHY_DAEMON_DIR", dir);
        auth::save_token_to(TOKEN, &auth::token_path_in(dir)).expect("the token");
        totp::save_seed_to(&totp::generate_seed(), &totp::seed_path_in(dir)).expect("the seed");
        auth::set_require_login_in(dir, true).expect("the login");
        let first = sealed::first_sealing(dir, &[]);
        assert!(first.closed.is_empty(), "{first:?}");
        let state = auth::AuthState::boot(
            "127.0.0.1:0".parse().expect("an address"),
            None,
            SessionEpoch::in_memory_detached(),
            &[],
            None,
        )
        .expect("the daemon starts");
        let (stop, stopped) = tokio::sync::watch::channel(false);
        let nothing = || PathBuf::from("does-not-exist");
        let app = router(
            None,
            nothing(),
            nothing(),
            StorePaths::default(),
            Instant::now(),
            stopped,
            Arc::clone(&state),
        );
        Daemon {
            store,
            app,
            _stop: stop,
        }
    }

    async fn get(&self, path: &str, name: header::HeaderName, value: &str) -> Response {
        let request = Request::builder()
            .uri(path)
            .header(name, value)
            .body(Body::empty())
            .expect("a request");
        let reply = self.app.clone().oneshot(request).await;
        reply.expect("the router answers")
    }

    /// The reply to a browser that sends `cookie`.
    async fn browse(&self, cookie: &str) -> Response {
        self.get("/api/about", header::COOKIE, cookie).await
    }

    async fn bearer(&self, token: &str) -> StatusCode {
        let value = format!("Bearer {token}");
        self.get("/api/about", header::AUTHORIZATION, &value)
            .await
            .status()
    }

    fn token(&self) -> String {
        token_in(self.store.path())
    }
}

fn token_in(store: &Path) -> String {
    auth::load_token_from(&auth::token_path_in(store))
        .expect("the token opens")
        .expect("a token")
}

fn now() -> u64 {
    let since = SystemTime::now().duration_since(UNIX_EPOCH);
    since.expect("the system clock").as_secs()
}

/// The `Cookie` header of a browser that signed in with `kind` ten minutes before the upgrade.
fn old_cookie(login: LoginId, kind: SessionKind) -> (u64, String) {
    let iat = now() - 600;
    let claims = Claims {
        iat,
        exp: now() + 1200,
        kind,
        login,
    };
    let value = cookie::sign(TOKEN, 0, &claims);
    (iat, format!("{}={value}", cookie::COOKIE_NAME))
}

/// The `Cookie` header that the browser sends after `reply`, when the reply sets the cookie.
fn cookie_set_by(reply: &Response) -> Option<String> {
    let set = reply.headers().get(header::SET_COOKIE)?;
    let pair = set.to_str().expect("text").split(';').next();
    pair.map(str::to_owned)
}

#[tokio::test]
async fn the_first_request_keeps_its_session() {
    let daemon = Daemon::start();
    let login = LoginId::mint();
    let (iat, old) = old_cookie(login, SessionKind::Remembered);

    // The first request of the page: its answer decides if the login card shows.
    let reply = daemon.get("/api/session", header::COOKIE, &old).await;
    let new = cookie_set_by(&reply).expect("a new cookie in the same reply");
    let body = reply.into_body().collect().await.expect("the body");
    let state: serde_json::Value = serde_json::from_slice(&body.to_bytes()).expect("JSON");
    assert_eq!(state["authed"], true, "{state}");

    let token = daemon.token();
    assert_ne!(token, TOKEN);
    let value = cookie::from_cookie_header(cookie::COOKIE_NAME, Some(&new)).expect("the cookie");
    let claims = cookie::verify_claims(&token, 0, &value, now()).expect("signed by the new token");
    assert_eq!(claims.login, login);
    assert_eq!(claims.iat, iat, "the absolute limit moved");
    assert_eq!(claims.kind, SessionKind::Remembered);
    let next = daemon.browse(&new).await;
    assert_eq!(next.status(), StatusCode::OK);
    assert_eq!(daemon.token(), token, "the token is replaced once");
}

#[tokio::test(flavor = "multi_thread", worker_threads = 8)]
async fn parallel_requests_replace_the_token_once() {
    let daemon = Arc::new(Daemon::start());
    let (_, old) = old_cookie(LoginId::mint(), SessionKind::Standard);
    let start = Arc::new(tokio::sync::Barrier::new(8));
    let requests: Vec<_> = (0..8)
        .map(|_| {
            let (daemon, old, start) = (Arc::clone(&daemon), old.clone(), Arc::clone(&start));
            tokio::spawn(async move {
                start.wait().await;
                daemon.browse(&old).await
            })
        })
        .collect();
    let mut cookies = Vec::new();
    for request in requests {
        let reply = request.await.expect("the request ends");
        assert_eq!(reply.status(), StatusCode::OK);
        cookies.push(cookie_set_by(&reply).expect("a new cookie in each reply"));
    }
    assert_ne!(daemon.token(), TOKEN);
    // A second replacement ends the cookies of the first one.
    for cookie in cookies {
        assert_eq!(daemon.browse(&cookie).await.status(), StatusCode::OK);
    }
}

#[tokio::test]
async fn another_login_signs_in_again() {
    let daemon = Daemon::start();
    let (_, first) = old_cookie(LoginId::mint(), SessionKind::Standard);
    let (_, other) = old_cookie(LoginId::mint(), SessionKind::Standard);
    assert_eq!(daemon.browse(&first).await.status(), StatusCode::OK);

    let refused = daemon.browse(&other).await;
    assert_eq!(refused.status(), StatusCode::UNAUTHORIZED);
    assert_eq!(cookie_set_by(&refused), None);
    assert_eq!(daemon.browse(&first).await.status(), StatusCode::OK);
    assert_eq!(daemon.bearer(TOKEN).await, StatusCode::UNAUTHORIZED);
    assert_eq!(daemon.bearer(&daemon.token()).await, StatusCode::OK);
}

#[tokio::test]
async fn a_failed_save_keeps_the_old_token() {
    let daemon = Daemon::start();
    let file = auth::token_path_in(daemon.store.path());
    let before = std::fs::read(&file).expect("the token file");
    // Each write of a secret takes this lock, and a folder cannot be locked. A read takes none.
    let lock = daemon.store.path().join("sealed.lock");
    std::fs::remove_file(&lock).expect("the lock of the store");
    std::fs::create_dir(&lock).expect("a folder in its place");

    let (_, old) = old_cookie(LoginId::mint(), SessionKind::Standard);
    let (_, other) = old_cookie(LoginId::mint(), SessionKind::Standard);
    for cookie in [&old, &other, &old] {
        assert_eq!(daemon.browse(cookie).await.status(), StatusCode::OK);
    }
    assert_eq!(daemon.bearer(TOKEN).await, StatusCode::OK);
    assert_eq!(std::fs::read(&file).expect("the token file"), before);
}

#[tokio::test]
async fn a_bearer_starts_no_replacement() {
    let daemon = Daemon::start();
    assert_eq!(daemon.bearer(TOKEN).await, StatusCode::OK);
    assert_eq!(daemon.token(), TOKEN);
}
