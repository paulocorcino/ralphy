//! Two daemons on one host name keep their own logins and devices: each one
//! sets, reads and clears its session and device cookies under names that
//! carry its id, and ignores the bare names.
#![expect(
    clippy::tests_outside_test_module,
    reason = "an integration test crate is the test module"
)]

use std::sync::Arc;
use std::time::Instant;

use axum::body::Body;
use axum::http::{header, Request, Response, StatusCode};
use ralphy_daemon::auth::{AuthPolicy, AuthState, RevokedLogins, SessionAuth};
use ralphy_daemon::cookie::CookieNames;
use ralphy_daemon::epoch::SessionEpoch;
use ralphy_daemon::identity::Identity;
use ralphy_daemon::totp::Seed;
use tower::ServiceExt;

/// The TOTP seed both daemons sign in under.
const SEED: &[u8] = b"12345678901234567890";

/// The token both daemons sign their cookies with, so a cookie value of one
/// daemon is valid on the other and only its name tells them apart.
const TOKEN: &str = "shared-token";

/// One daemon: its identity, its auth state, and its store.
struct Daemon {
    identity: Identity,
    auth: Arc<AuthState>,
    store: tempfile::TempDir,
}

impl Daemon {
    /// A daemon with its own id and login state, under a `Session` policy.
    fn new(name: &str) -> Daemon {
        let identity = Identity {
            id: ulid::Ulid::new(),
            name: name.to_owned(),
            avatar: "🐙".to_owned(),
        };
        let epoch = SessionEpoch::in_memory_detached();
        let session = SessionAuth {
            token: TOKEN.to_owned(),
            totp: Seed::from_bytes(SEED.to_vec()),
            password: None,
            epoch: epoch.clone(),
            revoked: RevokedLogins::default(),
        };
        let id = identity.id.to_string();
        let auth =
            AuthState::fixed_for_daemon(AuthPolicy::Session(Arc::new(session)), epoch, Some(&id));
        let store = tempfile::tempdir().expect("create a temporary store");
        Daemon {
            identity,
            auth,
            store,
        }
    }

    fn id(&self) -> String {
        self.identity.id.to_string()
    }

    /// Send `req` to a fresh router of this daemon.
    async fn send(&self, req: Request<Body>) -> Response<Body> {
        let (_stop, shutdown) = tokio::sync::watch::channel(false);
        let app = ralphy_daemon::router(
            Some(self.identity.clone()),
            self.store.path().join("repos.toml"),
            self.store.path().join("usage"),
            ralphy_daemon::StorePaths::default(),
            Instant::now(),
            shutdown,
            Arc::clone(&self.auth),
        );
        app.oneshot(req).await.expect("the router answers")
    }

    /// Sign in with the current code: the `name=value` pair of the session cookie.
    async fn sign_in(&self) -> String {
        let body = format!("code={}", code_now());
        let req = Request::post("/api/login")
            .header(header::CONTENT_TYPE, "application/x-www-form-urlencoded")
            .body(Body::from(body))
            .expect("a login request");
        let resp = self.send(req).await;
        assert_eq!(resp.status(), StatusCode::OK, "the login succeeds");
        session_pair(&resp).expect("the login sets a session cookie")
    }

    /// The status of a guarded route for a request with `cookie`.
    async fn guarded_status(&self, cookie: &str) -> StatusCode {
        let req = Request::get("/api/about")
            .header(header::COOKIE, cookie)
            .body(Body::empty())
            .expect("a guarded request");
        self.send(req).await.status()
    }
}

/// Every `Set-Cookie` of a response, as text.
fn set_cookies(resp: &Response<Body>) -> Vec<String> {
    resp.headers()
        .get_all(header::SET_COOKIE)
        .iter()
        .filter_map(|v| v.to_str().ok())
        .map(str::to_owned)
        .collect()
}

/// The `name=value` pair of the one session cookie a response sets.
fn session_pair(resp: &Response<Body>) -> Option<String> {
    set_cookies(resp)
        .into_iter()
        .filter(|c| c.starts_with("ralphy_session"))
        .find_map(|c| c.split(';').next().map(str::to_owned))
}

/// The current RFC 6238 code for [`SEED`].
fn code_now() -> String {
    use hmac::{Hmac, Mac};
    let now = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .expect("read the system clock")
        .as_secs();
    let mut mac = Hmac::<sha1::Sha1>::new_from_slice(SEED).expect("key the HMAC");
    mac.update(&(now / 30).to_be_bytes());
    let hs = mac.finalize().into_bytes();
    let off = usize::from(hs.last().expect("a SHA-1 digest is 20 bytes") & 0x0f);
    let [b0, b1, b2, b3] = *hs
        .get(off..)
        .and_then(<[u8]>::first_chunk::<4>)
        .expect("a SHA-1 digest is 20 bytes and the offset is at most 15");
    let bin = ((u32::from(b0) & 0x7f) << 24)
        | (u32::from(b1) << 16)
        | (u32::from(b2) << 8)
        | u32::from(b3);
    format!("{:06}", bin % 1_000_000)
}

#[tokio::test]
async fn a_login_sets_the_session_cookie_named_for_the_daemon() {
    let a = Daemon::new("daemon-a");
    let pair = a.sign_in().await;
    let (name, value) = pair.split_once('=').expect("a name=value pair");
    assert_eq!(name, format!("ralphy_session_{}", a.id()));
    assert!(!value.is_empty(), "the cookie has a value: {pair}");
}

#[tokio::test]
async fn the_device_cookie_is_named_for_the_daemon() {
    let a = Daemon::new("daemon-a");
    let req = Request::get("/api/session")
        .body(Body::empty())
        .expect("a session request");
    let resp = a.send(req).await;
    let prefix = format!("ralphy_device_{}=", a.id());
    let cookies = set_cookies(&resp);
    assert!(
        cookies.iter().any(|c| c.starts_with(&prefix)),
        "a device cookie named {prefix} in {cookies:?}"
    );
}

#[tokio::test]
async fn two_daemons_keep_their_own_logins() {
    let a = Daemon::new("daemon-a");
    let b = Daemon::new("daemon-b");
    let both = format!("{}; {}", a.sign_in().await, b.sign_in().await);
    assert_eq!(a.guarded_status(&both).await, StatusCode::OK);
    assert_eq!(b.guarded_status(&both).await, StatusCode::OK);
}

#[tokio::test]
async fn a_cookie_of_one_daemon_does_not_authorize_the_other() {
    let a = Daemon::new("daemon-a");
    let b = Daemon::new("daemon-b");
    let a_cookie = a.sign_in().await;
    assert_eq!(b.guarded_status(&a_cookie).await, StatusCode::UNAUTHORIZED);
}

#[tokio::test]
async fn the_old_session_cookie_name_is_ignored() {
    let a = Daemon::new("daemon-a");
    let pair = a.sign_in().await;
    let (_, value) = pair.split_once('=').expect("a name=value pair");
    let old = format!("ralphy_session={value}");
    assert_eq!(a.guarded_status(&old).await, StatusCode::UNAUTHORIZED);
}

#[tokio::test]
async fn logout_clears_the_cookie_named_for_the_daemon() {
    let a = Daemon::new("daemon-a");
    let pair = a.sign_in().await;
    let req = Request::post("/api/logout")
        .header(header::COOKIE, &pair)
        .body(Body::empty())
        .expect("a logout request");
    let resp = a.send(req).await;
    assert_eq!(resp.status(), StatusCode::OK);
    let prefix = format!("ralphy_session_{}=;", a.id());
    let cookies = set_cookies(&resp);
    assert!(
        cookies
            .iter()
            .any(|c| c.starts_with(&prefix) && c.contains("Max-Age=0")),
        "a clear of {prefix} in {cookies:?}"
    );
}

#[test]
fn a_daemon_without_identity_keeps_the_bare_names() {
    let names = CookieNames::for_daemon(None);
    assert_eq!(names.session, "ralphy_session");
    assert_eq!(names.device, "ralphy_device");
}

/// The `name=value` pair of the device cookie a response sets.
fn device_pair(resp: &Response<Body>) -> Option<String> {
    set_cookies(resp)
        .into_iter()
        .filter(|c| c.starts_with("ralphy_device"))
        .find_map(|c| c.split(';').next().map(str::to_owned))
}

/// `GET /api/session` with an optional cookie header.
async fn get_session(daemon: &Daemon, cookie: Option<&str>) -> Response<Body> {
    let mut req = Request::get("/api/session");
    if let Some(cookie) = cookie {
        req = req.header(header::COOKIE, cookie);
    }
    daemon
        .send(req.body(Body::empty()).expect("a session request"))
        .await
}

/// The text of a response body.
async fn body_text(resp: Response<Body>) -> String {
    let bytes = axum::body::to_bytes(resp.into_body(), usize::MAX)
        .await
        .expect("read the body");
    String::from_utf8_lossy(&bytes).into_owned()
}

#[tokio::test]
async fn the_named_device_cookie_is_read_back_and_not_minted_again() {
    let a = Daemon::new("daemon-a");
    let first = get_session(&a, None).await;
    let pair = device_pair(&first).expect("the first visit mints a device cookie");
    let second = get_session(&a, Some(&pair)).await;
    assert_eq!(
        device_pair(&second),
        None,
        "a known device is not minted again: {:?}",
        set_cookies(&second)
    );
}

#[tokio::test]
async fn the_named_session_cookie_signs_in_and_the_bare_name_does_not() {
    let a = Daemon::new("daemon-a");
    let pair = a.sign_in().await;
    let (_, value) = pair.split_once('=').expect("a name=value pair");
    let named = body_text(get_session(&a, Some(&pair)).await).await;
    assert!(named.contains("\"authed\":true"), "named cookie: {named}");
    let bare = format!("ralphy_session={value}");
    let old = body_text(get_session(&a, Some(&bare)).await).await;
    assert!(old.contains("\"authed\":false"), "bare cookie: {old}");
}
