//! The setup gate (ADR-0102 D6, D7): while the require-login marker is on, no
//! TOTP seed is armed and the first-run setup is pending, the daemon serves only
//! the page, the setup code trade, a peer with the token and, with the setup cookie,
//! the steps that arm the login. Drives one router in process, on either bind.
//!
//! Every test sets `RALPHY_DAEMON_DIR` to its own store, and nextest runs each
//! test in its own process, so no two values race. The setup code is a secret:
//! a test reads it from the store and never prints it.
#![expect(
    clippy::tests_outside_test_module,
    reason = "an integration test crate is the test module"
)]
#![expect(
    clippy::disallowed_methods,
    reason = "nextest runs each test in its own process, so a test may change its environment"
)]

use std::time::{Instant, SystemTime, UNIX_EPOCH};

use axum::body::Body;
use axum::http::{header, Request, Response, StatusCode};
use hmac::{Hmac, Mac};
use http_body_util::BodyExt;
use ralphy_daemon::auth::{self, AuthState};
use ralphy_daemon::epoch::SessionEpoch;
use ralphy_daemon::identity;
use ralphy_daemon::setup::{self, FirstStart};
use ralphy_daemon::totp;
use sha1::Sha1;
use tower::ServiceExt;

/// The catalog code of a refusal of the gate.
const GATE_REFUSAL: &str = "setup-code-required";

/// The catalog code of a reply body, or the body itself when it has none.
fn code_of(body: &str) -> String {
    serde_json::from_str::<serde_json::Value>(body)
        .ok()
        .and_then(|v| {
            v.pointer("/failure/code")
                .and_then(serde_json::Value::as_str)
                .map(str::to_owned)
        })
        .unwrap_or_else(|| body.to_owned())
}

/// How a test daemon binds, and whether its store has an access token.
struct Posture {
    bind: &'static str,
    token: bool,
}

const LOOPBACK: Posture = Posture {
    bind: "127.0.0.1:7257",
    token: true,
};

/// One loopback daemon over a temp store, with a pending setup.
struct Daemon {
    store: tempfile::TempDir,
    setup_cookie_name: String,
    app: axum::Router,
    _stop: tokio::sync::watch::Sender<bool>,
}

impl Daemon {
    /// A loopback daemon whose store has the require-login marker when
    /// `require_login`, an access token, no seed, and a pending setup.
    fn new(require_login: bool) -> Daemon {
        Daemon::with(require_login, &LOOPBACK)
    }

    /// As [`Daemon::new`], bound and keyed as `posture` says.
    fn with(require_login: bool, posture: &Posture) -> Daemon {
        let store = tempfile::tempdir().expect("a temp store");
        std::env::set_var("RALPHY_DAEMON_DIR", store.path());
        let start = setup::first_start(store.path(), "build-box").expect("the first start");
        assert!(matches!(start, FirstStart::Pending(_)), "a pending setup");
        if posture.token {
            auth::ensure_token_at(&auth::token_path_in(store.path())).expect("write a token");
        }
        auth::set_require_login_in(store.path(), require_login).expect("write the marker");
        let identity = identity::load_from(&store.path().join("daemon.toml"))
            .expect("read the identity")
            .expect("the first start names the daemon");
        let id = identity.id.to_string();
        let auth = AuthState::boot(
            posture.bind.parse().expect("a valid bound address"),
            None,
            SessionEpoch::in_memory_detached(),
            &[],
            Some(&id),
        )
        .expect("the daemon boots");
        let (stop, shutdown) = tokio::sync::watch::channel(false);
        let app = ralphy_daemon::router(
            Some(identity),
            store.path().join("repos.toml"),
            store.path().join("usage"),
            ralphy_daemon::StorePaths::default(),
            Instant::now(),
            shutdown,
            auth,
        );
        Daemon {
            store,
            setup_cookie_name: format!("ralphy_setup_{id}"),
            app,
            _stop: stop,
        }
    }

    /// Send `method path` with a form `body` and the `Cookie` header `cookies`.
    async fn send(&self, method: &str, path: &str, body: &str, cookies: &str) -> Response<Body> {
        let mut req = Request::builder()
            .method(method)
            .uri(path)
            .header(header::CONTENT_TYPE, "application/x-www-form-urlencoded");
        if !cookies.is_empty() {
            req = req.header(header::COOKIE, cookies);
        }
        let req = req.body(Body::from(body.to_owned())).expect("a request");
        self.app
            .clone()
            .oneshot(req)
            .await
            .expect("the router answers")
    }

    /// Trade the setup code of the store: the `name=value` pair of the cookie.
    async fn setup_cookie(&self) -> String {
        let code = std::fs::read_to_string(self.store.path().join("setup-code"))
            .expect("read the setup code");
        let resp = self
            .send(
                "POST",
                "/api/setup/code",
                &format!("code={}", code.trim()),
                "",
            )
            .await;
        assert_eq!(resp.status(), StatusCode::OK, "the right code is accepted");
        cookie_pair(&resp, &self.setup_cookie_name).expect("the trade sets a setup cookie")
    }
}

/// The `name=value` pair of the cookie `name` that `resp` sets.
fn cookie_pair(resp: &Response<Body>, name: &str) -> Option<String> {
    resp.headers()
        .get_all(header::SET_COOKIE)
        .iter()
        .filter_map(|v| v.to_str().ok())
        .find(|c| c.starts_with(&format!("{name}=")))
        .and_then(|c| c.split(';').next().map(str::to_owned))
}

async fn body_text(resp: Response<Body>) -> String {
    let bytes = resp
        .into_body()
        .collect()
        .await
        .expect("read the body")
        .to_bytes();
    String::from_utf8_lossy(&bytes).into_owned()
}

/// The status and the body of `resp`.
async fn answer(resp: Response<Body>) -> (StatusCode, String) {
    let status = resp.status();
    (status, body_text(resp).await)
}

/// The current RFC 6238 code of the pending seed in `store`.
fn pending_code(store: &std::path::Path) -> String {
    let seed = totp::load_seed_from(&totp::pending_seed_path_in(store))
        .expect("read the pending seed")
        .expect("the enroll left a pending seed");
    let key = data_encoding::BASE32_NOPAD
        .decode(seed.secret_base32().as_bytes())
        .expect("a base32 seed");
    let now = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .expect("read the system clock")
        .as_secs();
    let mut mac = Hmac::<Sha1>::new_from_slice(&key).expect("key the HMAC");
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
async fn the_setup_gate_serves_only_the_code_page_and_the_setup_code_route() {
    let daemon = Daemon::new(true);
    let (status, _) = answer(daemon.send("GET", "/", "", "").await).await;
    assert_eq!(status, StatusCode::OK, "the page shell is served");
    let wrong_code = daemon
        .send("POST", "/api/setup/code", "code=000000", "")
        .await;
    let (status, body) = answer(wrong_code).await;
    assert_eq!(
        status,
        StatusCode::UNAUTHORIZED,
        "a wrong code is refused by the route"
    );
    assert_ne!(code_of(&body), GATE_REFUSAL, "the code route is reached");
    for (method, path) in [
        ("GET", "/api/repos"),
        ("GET", "/api/setup"),
        ("POST", "/api/security/password"),
        ("POST", "/api/setup/open"),
        ("POST", "/api/setup/dismiss"),
    ] {
        let (status, body) = answer(daemon.send(method, path, "", "").await).await;
        assert_eq!(
            (status, code_of(&body).as_str()),
            (StatusCode::UNAUTHORIZED, GATE_REFUSAL),
            "{method} {path} with no setup cookie"
        );
    }
}

/// A peer has the token, so it needs no setup; the setup itself still needs the code.
#[tokio::test]
async fn the_setup_gate_serves_a_peer_that_has_the_token() {
    let daemon = Daemon::new(true);
    let token = auth::load_token_from(&auth::token_path_in(daemon.store.path()));
    let token = token.expect("read the token").expect("a token");
    let ask = async |method: &str, path: &str, token: &str| {
        let req = Request::builder().method(method).uri(path);
        let req = req.header("Authorization", format!("Bearer {token}"));
        let sent = daemon.app.clone().oneshot(req.body(Body::empty()).unwrap());
        sent.await.expect("the router answers").status().as_u16()
    };
    for path in ["/api/about", "/api/peer/hello", "/api/repos"] {
        assert_eq!(ask("GET", path, &token).await, 200, "{path}");
        assert_eq!(ask("GET", path, "x").await, 401, "{path}");
    }
    for path in ["/api/setup/dismiss", "/api/security/require-login"] {
        assert_eq!(ask("POST", path, &token).await, 401, "{path}");
    }
}

#[tokio::test]
async fn the_setup_gate_lets_the_security_step_through_with_the_setup_cookie() {
    let daemon = Daemon::new(true);
    let cookie = daemon.setup_cookie().await;
    let resp = daemon
        .send("POST", "/api/security/totp/enroll", "", &cookie)
        .await;
    assert_eq!(
        resp.status(),
        StatusCode::OK,
        "enroll with the setup cookie"
    );
    let resp = daemon
        .send(
            "POST",
            "/api/security/password",
            "password=a-long-secret",
            &cookie,
        )
        .await;
    assert_eq!(
        resp.status(),
        StatusCode::OK,
        "password with the setup cookie"
    );
    let cookie = daemon.setup_cookie().await;
    let (status, body) = answer(daemon.send("GET", "/api/identity", "", &cookie).await).await;
    assert_eq!(status, StatusCode::OK, "step 1 reads the name: {body}");
    assert!(body.contains("\"name\""), "the identity has a name: {body}");
    let (status, body) = answer(daemon.send("GET", "/api/repos", "", &cookie).await).await;
    assert_eq!(
        (status, code_of(&body).as_str()),
        (StatusCode::UNAUTHORIZED, GATE_REFUSAL),
        "the setup cookie opens only the setup"
    );
}

/// Enroll and confirm a seed with the setup cookie; the code that confirmed it.
async fn arm_seed(daemon: &Daemon) -> String {
    let cookie = daemon.setup_cookie().await;
    let resp = daemon
        .send("POST", "/api/security/totp/enroll", "", &cookie)
        .await;
    assert_eq!(resp.status(), StatusCode::OK, "enroll");
    let code = pending_code(daemon.store.path());
    let form = format!("code={code}");
    let confirm = daemon.send("POST", "/api/security/totp/confirm", &form, &cookie);
    let (status, body) = answer(confirm.await).await;
    assert_eq!(status, StatusCode::OK, "confirm");
    assert!(
        body.contains("\"confirmed\":true"),
        "the code confirms: {body}"
    );
    code
}

#[tokio::test]
async fn the_setup_gate_ends_when_the_seed_is_armed() {
    let daemon = Daemon::new(true);
    let code = arm_seed(&daemon).await;
    let (status, body) = answer(daemon.send("GET", "/api/repos", "", "").await).await;
    assert_eq!(
        (status, body.as_str()),
        (StatusCode::UNAUTHORIZED, "login required"),
        "the login decides once the seed is armed"
    );
    let login = daemon
        .send("POST", "/api/login", &format!("code={code}"), "")
        .await;
    assert_eq!(login.status(), StatusCode::OK, "the login is accepted");
    let session = login
        .headers()
        .get_all(header::SET_COOKIE)
        .iter()
        .filter_map(|v| v.to_str().ok())
        .find(|c| c.starts_with("ralphy_session"))
        .and_then(|c| c.split(';').next().map(str::to_owned))
        .expect("the login sets a session cookie");
    let resp = daemon.send("GET", "/api/repos", "", &session).await;
    assert_eq!(resp.status(), StatusCode::OK, "a session reaches the data");
}

#[tokio::test]
async fn the_setup_gate_holds_after_a_setup_with_no_seed() {
    let daemon = Daemon::new(true);
    setup::finish(daemon.store.path()).expect("finish the setup");
    let (status, body) = answer(daemon.send("GET", "/api/repos", "", "").await).await;
    assert_eq!(
        (status, code_of(&body).as_str()),
        (StatusCode::UNAUTHORIZED, GATE_REFUSAL)
    );
}

/// The console setup writes the seed from another process while this daemon runs.
#[tokio::test]
async fn the_setup_gate_ends_when_the_console_arms_the_seed() {
    let daemon = Daemon::new(true);
    let seed = totp::Seed::from_bytes(b"12345678901234567890".to_vec());
    totp::save_seed_to(&seed, &totp::seed_path_in(daemon.store.path())).expect("arm the seed");
    setup::finish(daemon.store.path()).expect("finish the setup");
    let (status, body) = answer(daemon.send("GET", "/api/repos", "", "").await).await;
    assert_eq!(
        (status, body.as_str()),
        (StatusCode::UNAUTHORIZED, "login required")
    );
}

#[tokio::test]
async fn a_login_that_cannot_start_is_not_turned_on() {
    let daemon = Daemon::new(false);
    let store = daemon.store.path();
    let seed = totp::Seed::from_bytes(b"12345678901234567890".to_vec());
    totp::save_seed_to(&seed, &totp::seed_path_in(store)).expect("arm the seed");
    std::fs::create_dir(store.join("daemon-revoked-logins")).expect("block the revoked logins");
    let path = "/api/security/require-login";
    let resp = daemon.send("POST", path, "enable=true", "").await;
    assert_eq!(resp.status(), StatusCode::INTERNAL_SERVER_ERROR);
    assert!(!auth::require_login_enabled_in(store), "the setting is off");
}

#[tokio::test]
async fn the_setup_does_not_finish_while_the_required_login_has_no_seed() {
    let daemon = Daemon::new(true);
    let cookie = daemon.setup_cookie().await;
    let resp = daemon.send("POST", "/api/setup/finish", "", &cookie).await;
    let (status, body) = answer(resp).await;
    assert_eq!(
        (status, code_of(&body).as_str()),
        (StatusCode::CONFLICT, "setup-needs-authenticator")
    );
    let state = setup::read_state(daemon.store.path()).expect("read the setup state");
    assert!(!state.is_done(), "the setup stays pending");
}

/// The `gate` field of `GET /api/setup`, with the setup cookie.
async fn reported_gate(daemon: &Daemon) -> bool {
    let cookie = daemon.setup_cookie().await;
    let (status, body) = answer(daemon.send("GET", "/api/setup", "", &cookie).await).await;
    assert_eq!(status, StatusCode::OK, "the setup state: {body}");
    let reply: serde_json::Value = serde_json::from_str(&body).expect("a JSON reply");
    reply
        .get("gate")
        .and_then(serde_json::Value::as_bool)
        .expect("the reply has gate")
}

#[tokio::test]
async fn the_setup_state_reports_the_gate() {
    assert!(reported_gate(&Daemon::new(true)).await, "on the gate");
    assert!(
        !reported_gate(&Daemon::new(false)).await,
        "on an open loopback daemon"
    );
}

#[tokio::test]
async fn the_setup_gate_needs_no_bearer_on_a_network_bind() {
    let network = Posture {
        bind: "0.0.0.0:7257",
        token: false,
    };
    let daemon = Daemon::with(true, &network);
    let (status, _) = answer(daemon.send("GET", "/", "", "").await).await;
    assert_eq!(status, StatusCode::OK, "the page shell is served");
    let (status, body) = answer(daemon.send("GET", "/api/session", "", "").await).await;
    assert_eq!(status, StatusCode::OK, "the session state is served");
    assert!(
        body.contains("\"authed\":true"),
        "the page shows no login it cannot pass: {body}"
    );
    let cookie = daemon.setup_cookie().await;
    let resp = daemon
        .send("POST", "/api/security/totp/enroll", "", &cookie)
        .await;
    assert_eq!(
        resp.status(),
        StatusCode::OK,
        "enroll with the setup cookie"
    );
    for cookies in ["", cookie.as_str()] {
        let (status, body) = answer(daemon.send("GET", "/api/repos", "", cookies).await).await;
        assert_eq!(
            (status, code_of(&body).as_str()),
            (StatusCode::UNAUTHORIZED, GATE_REFUSAL),
            "the data stays closed with cookies {:?}",
            !cookies.is_empty()
        );
    }
    let (status, body) = answer(daemon.send("GET", "/ws", "", "").await).await;
    assert_eq!(
        (status, code_of(&body).as_str()),
        (StatusCode::UNAUTHORIZED, GATE_REFUSAL),
        "the socket stays closed with no cookie"
    );
}

#[tokio::test]
async fn the_setup_cookie_opens_nothing_on_a_network_bind_once_the_seed_is_armed() {
    let network = Posture {
        bind: "0.0.0.0:7257",
        token: true,
    };
    let daemon = Daemon::with(true, &network);
    let cookie = daemon.setup_cookie().await;
    arm_seed(&daemon).await;
    let (status, body) = answer(
        daemon
            .send("POST", "/api/security/totp/enroll", "", &cookie)
            .await,
    )
    .await;
    assert_eq!(
        (status, body.as_str()),
        (StatusCode::UNAUTHORIZED, "login required"),
        "the login decides once the seed is armed"
    );
}

#[tokio::test]
async fn arming_the_seed_on_the_gate_turns_the_login_on_without_a_token() {
    let no_token = Posture {
        bind: "127.0.0.1:7257",
        token: false,
    };
    let daemon = Daemon::with(true, &no_token);
    arm_seed(&daemon).await;
    let (status, body) = answer(daemon.send("GET", "/api/repos", "", "").await).await;
    assert_eq!(
        (status, body.as_str()),
        (StatusCode::UNAUTHORIZED, "login required"),
        "the armed seed needs a login"
    );
}

#[tokio::test]
async fn an_unreadable_setup_state_keeps_the_gate_closed() {
    let daemon = Daemon::new(true);
    std::fs::write(
        daemon.store.path().join("setup.toml"),
        "status = \"maybe\"\n",
    )
    .expect("write a broken setup state");
    let (status, body) = answer(daemon.send("GET", "/api/repos", "", "").await).await;
    assert_eq!(
        (status, code_of(&body).as_str()),
        (StatusCode::UNAUTHORIZED, GATE_REFUSAL),
        "a setup state that cannot be read is not done"
    );
}
