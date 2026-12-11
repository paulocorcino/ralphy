//! The first-run setup routes over a real store (ADR-0102 D5, D12): the setup
//! code is traded once for a setup cookie, under every bind policy, and never
//! reaches a log. Each store is a temp dir; no test sets an env var.
#![expect(
    clippy::tests_outside_test_module,
    reason = "an integration test crate is the test module"
)]

use std::path::Path;
use std::sync::{Arc, Mutex};
use std::time::Instant;

use axum::body::Body;
use axum::http::{header, Request, Response, StatusCode};
use http_body_util::BodyExt;
use ralphy_daemon::auth::{AuthPolicy, AuthState, RevokedLogins, SessionAuth};
use ralphy_daemon::cookie::{self, Claims, CookieNames, LoginId, SessionKind};
use ralphy_daemon::epoch::SessionEpoch;
use ralphy_daemon::identity::{self, Identity};
use ralphy_daemon::setup::{self, FirstStart};
use ralphy_daemon::totp::Seed;
use tower::ServiceExt;

#[path = "support/golden.rs"]
mod golden;

const TOKEN: &str = "setup-test-token";

/// The bind policies a setup route sits behind.
#[derive(Clone, Copy, Debug)]
enum Policy {
    Localhost,
    Bearer,
    Session,
}

/// One daemon with a pending setup: its store, its identity and one router,
/// so the setup cookie it signs stays valid across requests.
struct Daemon {
    store: tempfile::TempDir,
    identity: Identity,
    app: axum::Router,
    /// The credential the policy asks for: a bearer or a session cookie.
    credential: Option<(header::HeaderName, String)>,
    _stop: tokio::sync::watch::Sender<bool>,
}

impl Daemon {
    fn new(policy: Policy) -> Daemon {
        let store = tempfile::tempdir().expect("create a temporary store");
        let start = setup::first_start(store.path(), "build-box").expect("the first start");
        assert!(matches!(start, FirstStart::Pending(_)), "a pending setup");
        let identity = identity::load_from(&store.path().join("daemon.toml"))
            .expect("read the identity")
            .expect("the first start names the daemon");
        let (auth, credential) = auth_for(policy, &identity);
        let (stop, shutdown) = tokio::sync::watch::channel(false);
        let app = ralphy_daemon::router(
            Some(identity.clone()),
            store.path().join("repos.toml"),
            store.path().join("usage"),
            ralphy_daemon::StorePaths::default(),
            Instant::now(),
            shutdown,
            auth,
        );
        Daemon {
            store,
            identity,
            app,
            credential,
            _stop: stop,
        }
    }

    /// The setup code in the store. A secret: never printed by a test.
    fn code(&self) -> String {
        std::fs::read_to_string(self.store.path().join("setup-code"))
            .expect("read the setup code")
            .trim()
            .to_owned()
    }

    fn setup_cookie_name(&self) -> String {
        format!("ralphy_setup_{}", self.identity.id)
    }

    /// Send `method path` with a form `body`, the policy's credential and
    /// `setup_cookie` (a `name=value` pair) when given.
    async fn send(
        &self,
        method: &str,
        path: &str,
        body: &str,
        setup_cookie: Option<&str>,
    ) -> Response<Body> {
        let mut req = Request::builder()
            .method(method)
            .uri(path)
            .header(header::CONTENT_TYPE, "application/x-www-form-urlencoded");
        let mut cookies: Vec<String> = setup_cookie.map(str::to_owned).into_iter().collect();
        match &self.credential {
            Some((name, value)) if *name == header::COOKIE => cookies.push(value.clone()),
            Some((name, value)) => req = req.header(name, value),
            None => {}
        }
        if !cookies.is_empty() {
            req = req.header(header::COOKIE, cookies.join("; "));
        }
        let req = req.body(Body::from(body.to_owned())).expect("a request");
        self.app
            .clone()
            .oneshot(req)
            .await
            .expect("the router answers")
    }

    /// Trade the right code: the `name=value` pair of the setup cookie.
    async fn trade(&self) -> String {
        let resp = self
            .send(
                "POST",
                "/api/setup/code",
                &format!("code={}", self.code()),
                None,
            )
            .await;
        assert_eq!(resp.status(), StatusCode::OK, "the right code is accepted");
        setup_cookie(&resp, &self.setup_cookie_name()).expect("the trade sets a setup cookie")
    }
}

/// The auth state of `policy`, and the credential a request needs under it.
fn auth_for(
    policy: Policy,
    identity: &Identity,
) -> (Arc<AuthState>, Option<(header::HeaderName, String)>) {
    match policy {
        Policy::Localhost => (AuthState::localhost(), None),
        Policy::Bearer => (
            AuthState::fixed(
                AuthPolicy::Bearer(TOKEN.to_owned()),
                SessionEpoch::in_memory_detached(),
            ),
            Some((header::AUTHORIZATION, format!("Bearer {TOKEN}"))),
        ),
        Policy::Session => session_auth(identity),
    }
}

fn session_auth(identity: &Identity) -> (Arc<AuthState>, Option<(header::HeaderName, String)>) {
    let epoch = SessionEpoch::in_memory_detached();
    let session = SessionAuth {
        token: TOKEN.to_owned(),
        totp: Seed::from_bytes(b"12345678901234567890".to_vec()),
        password: None,
        epoch: epoch.clone(),
        revoked: RevokedLogins::default(),
    };
    let id = identity.id.to_string();
    let now = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .expect("read the clock")
        .as_secs();
    let claims = Claims {
        iat: now,
        exp: now + 600,
        kind: SessionKind::Standard,
        login: LoginId::mint(),
    };
    let value = cookie::sign(TOKEN, epoch.get(), &claims);
    let name = CookieNames::for_daemon(Some(&id)).session;
    let auth =
        AuthState::fixed_for_daemon(AuthPolicy::Session(Arc::new(session)), epoch, Some(&id));
    (auth, Some((header::COOKIE, format!("{name}={value}"))))
}

/// Every `Set-Cookie` of a response.
fn set_cookies(resp: &Response<Body>) -> Vec<String> {
    resp.headers()
        .get_all(header::SET_COOKIE)
        .iter()
        .filter_map(|v| v.to_str().ok())
        .map(str::to_owned)
        .collect()
}

/// The full `Set-Cookie` line of the setup cookie `name`.
fn setup_cookie_line(resp: &Response<Body>, name: &str) -> Option<String> {
    set_cookies(resp)
        .into_iter()
        .find(|c| c.starts_with(&format!("{name}=")))
}

/// The `name=value` pair of the setup cookie `name`.
fn setup_cookie(resp: &Response<Body>, name: &str) -> Option<String> {
    setup_cookie_line(resp, name).and_then(|c| c.split(';').next().map(str::to_owned))
}

fn any_setup_cookie(resp: &Response<Body>) -> bool {
    set_cookies(resp)
        .iter()
        .any(|c| c.starts_with("ralphy_setup"))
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

#[tokio::test]
async fn a_setup_route_without_the_setup_cookie_is_refused_on_every_policy() {
    for policy in [Policy::Localhost, Policy::Bearer, Policy::Session] {
        let daemon = Daemon::new(policy);
        let guarded = daemon.send("GET", "/api/identity", "", None).await;
        assert_eq!(
            guarded.status(),
            StatusCode::OK,
            "{policy:?}: the policy's credential passes the guard"
        );
        for (method, path, body) in [
            ("GET", "/api/setup", ""),
            ("POST", "/api/setup/identity", "name=kiln&avatar=1"),
            ("POST", "/api/setup/step", "step=name&outcome=done"),
            ("POST", "/api/setup/finish", ""),
        ] {
            let resp = daemon.send(method, path, body, None).await;
            assert_eq!(
                resp.status(),
                StatusCode::UNAUTHORIZED,
                "{policy:?}: {method} {path} with no setup cookie"
            );
        }
        let state = setup::read_state(daemon.store.path()).expect("read the setup state");
        assert!(!state.is_done(), "{policy:?}: the setup is still pending");
    }
}

#[tokio::test]
async fn a_wrong_setup_code_is_refused() {
    let daemon = Daemon::new(Policy::Localhost);
    let resp = daemon
        .send("POST", "/api/setup/code", "code=0123456789abcdef", None)
        .await;
    assert_eq!(resp.status(), StatusCode::UNAUTHORIZED);
    assert!(
        !any_setup_cookie(&resp),
        "a wrong code sets no setup cookie"
    );
}

#[tokio::test]
async fn repeated_wrong_setup_codes_are_throttled() {
    let daemon = Daemon::new(Policy::Localhost);
    for attempt in 1..=5 {
        let resp = daemon
            .send("POST", "/api/setup/code", "code=wrong", None)
            .await;
        assert_eq!(resp.status(), StatusCode::UNAUTHORIZED, "attempt {attempt}");
    }
    let sixth = daemon
        .send("POST", "/api/setup/code", "code=wrong", None)
        .await;
    assert_eq!(sixth.status(), StatusCode::TOO_MANY_REQUESTS);
    assert!(
        sixth.headers().contains_key(header::RETRY_AFTER),
        "a throttled answer says when to try again"
    );
    let right = daemon
        .send(
            "POST",
            "/api/setup/code",
            &format!("code={}", daemon.code()),
            None,
        )
        .await;
    assert_eq!(
        right.status(),
        StatusCode::TOO_MANY_REQUESTS,
        "the right code waits for the lockout too"
    );
    assert!(
        !any_setup_cookie(&right),
        "a throttled trade sets no cookie"
    );
}

#[tokio::test]
async fn the_setup_code_in_a_query_string_is_ignored() {
    let daemon = Daemon::new(Policy::Localhost);
    let path = format!("/api/setup/code?code={}", daemon.code());
    let resp = daemon.send("POST", &path, "", None).await;
    assert!(
        resp.status().is_client_error(),
        "a code in the query string is not read: {}",
        resp.status()
    );
    assert!(!any_setup_cookie(&resp), "no setup cookie");
}

#[tokio::test]
async fn a_right_setup_code_sets_the_setup_cookie() {
    let daemon = Daemon::new(Policy::Localhost);
    let resp = daemon
        .send(
            "POST",
            "/api/setup/code",
            &format!("code={}", daemon.code()),
            None,
        )
        .await;
    assert_eq!(resp.status(), StatusCode::OK);
    let line = setup_cookie_line(&resp, &daemon.setup_cookie_name())
        .expect("the setup cookie is named for the daemon id");
    assert!(line.contains("HttpOnly"), "{line}");
    assert!(line.contains("SameSite=Strict"), "{line}");
    let pair = line.split(';').next().unwrap_or_default().to_owned();

    let state = daemon.send("GET", "/api/setup", "", Some(&pair)).await;
    assert_eq!(state.status(), StatusCode::OK);
    let body = body_text(state).await;
    assert!(body.contains("\"status\":\"pending\""), "{body}");
}

#[tokio::test]
async fn a_rename_through_the_setup_changes_the_identity() {
    let daemon = Daemon::new(Policy::Localhost);
    let cookie = daemon.trade().await;
    let resp = daemon
        .send(
            "POST",
            "/api/setup/identity",
            "name=kiln&avatar=2",
            Some(&cookie),
        )
        .await;
    assert_eq!(resp.status(), StatusCode::OK);

    let shown = daemon.send("GET", "/api/identity", "", None).await;
    let body = body_text(shown).await;
    assert!(body.contains("\"name\":\"kiln\""), "{body}");
    let avatar = identity::AVATARS.get(2).copied().unwrap_or_default();
    assert!(body.contains(avatar), "the avatar is the third one: {body}");
    let on_disk = identity::load_from(&daemon.store.path().join("daemon.toml"))
        .expect("read the identity")
        .expect("an identity");
    assert_eq!(on_disk.name, "kiln");
    assert_eq!(
        on_disk.id, daemon.identity.id,
        "a rename keeps the daemon id"
    );
}

#[tokio::test]
async fn an_invalid_name_is_refused_with_its_reason() {
    let daemon = Daemon::new(Policy::Localhost);
    let cookie = daemon.trade().await;
    let resp = daemon
        .send(
            "POST",
            "/api/setup/identity",
            "name=run&avatar=0",
            Some(&cookie),
        )
        .await;
    assert_eq!(resp.status(), StatusCode::BAD_REQUEST);
    let body = body_text(resp).await;
    assert!(body.contains("reserved"), "{body}");
    let on_disk = identity::load_from(&daemon.store.path().join("daemon.toml"))
        .expect("read the identity")
        .expect("an identity");
    assert_eq!(on_disk.name, daemon.identity.name, "the name is unchanged");
}

/// Each ok reply of a setup route is the shared reply file the UI tests read.
#[tokio::test]
async fn every_setup_reply_matches_its_shared_file() {
    let daemon = Daemon::new(Policy::Localhost);
    let code = format!("code={}", daemon.code());
    let traded = daemon.send("POST", "/api/setup/code", &code, None).await;
    let cookie = setup_cookie(&traded, &daemon.setup_cookie_name());
    let mut replies = vec![("/api/setup/code", traded)];
    for (method, path, body) in [
        ("GET", "/api/setup", ""),
        ("POST", "/api/setup/identity", "name=kiln&avatar=2"),
        ("POST", "/api/setup/step", "step=name&outcome=done"),
        ("POST", "/api/setup/finish", ""),
    ] {
        let resp = daemon.send(method, path, body, cookie.as_deref()).await;
        replies.push((path, resp));
    }
    for (path, resp) in replies {
        assert_eq!(resp.status(), StatusCode::OK, "{path}");
        let reply = serde_json::from_str(&body_text(resp).await).expect("a JSON reply");
        golden::check(&path.trim_start_matches('/').replace('/', "-"), reply, &[]);
    }
}

/// The audit lines of `store` whose `event` is `kind`.
fn audit_lines(store: &Path, kind: &str) -> usize {
    let text = std::fs::read_to_string(store.join("daemon-audit.jsonl")).unwrap_or_default();
    text.lines()
        .filter_map(|l| serde_json::from_str::<serde_json::Value>(l).ok())
        .filter(|v| v["event"] == kind)
        .count()
}

#[tokio::test]
async fn the_setup_start_and_end_are_in_the_audit_log() {
    let daemon = Daemon::new(Policy::Localhost);
    let cookie = daemon.trade().await;
    let resp = daemon
        .send("POST", "/api/setup/finish", "", Some(&cookie))
        .await;
    assert_eq!(resp.status(), StatusCode::OK);
    assert_eq!(audit_lines(daemon.store.path(), "setup_started"), 1);
    assert_eq!(audit_lines(daemon.store.path(), "setup_finished"), 1);
}

#[tokio::test]
async fn the_setup_routes_answer_conflict_after_the_setup_is_done() {
    let daemon = Daemon::new(Policy::Localhost);
    let code = daemon.code();
    let cookie = daemon.trade().await;
    let resp = daemon
        .send("POST", "/api/setup/finish", "", Some(&cookie))
        .await;
    assert_eq!(resp.status(), StatusCode::OK);
    let again = daemon
        .send("POST", "/api/setup/code", &format!("code={code}"), None)
        .await;
    assert_eq!(again.status(), StatusCode::CONFLICT);
    assert!(
        !daemon.store.path().join("setup-code").exists(),
        "the finish deletes the setup code"
    );
}

/// The text the log received.
#[derive(Clone, Default)]
struct Written(Arc<Mutex<Vec<u8>>>);

impl std::io::Write for Written {
    fn write(&mut self, buf: &[u8]) -> std::io::Result<usize> {
        self.0.lock().expect("a test lock").extend_from_slice(buf);
        Ok(buf.len())
    }
    fn flush(&mut self) -> std::io::Result<()> {
        Ok(())
    }
}

impl<'a> tracing_subscriber::fmt::MakeWriter<'a> for Written {
    type Writer = Self;
    fn make_writer(&'a self) -> Self {
        self.clone()
    }
}

#[tokio::test(flavor = "current_thread")]
async fn the_setup_routes_never_log_the_code() {
    // Global, so the blocking pool's threads log here too; nextest gives this
    // test its own process.
    let written = Written::default();
    let subscriber = tracing_subscriber::fmt()
        .with_writer(written.clone())
        .with_max_level(tracing::Level::TRACE)
        .with_ansi(false)
        .finish();
    tracing::subscriber::set_global_default(subscriber).expect("the one log of this process");

    let daemon = Daemon::new(Policy::Localhost);
    let code = daemon.code();
    let wrong = daemon
        .send("POST", "/api/setup/code", "code=0123456789abcdef", None)
        .await;
    assert_eq!(wrong.status(), StatusCode::UNAUTHORIZED);
    let cookie = daemon.trade().await;
    let finish = daemon
        .send("POST", "/api/setup/finish", "", Some(&cookie))
        .await;
    assert_eq!(finish.status(), StatusCode::OK);

    let log = String::from_utf8_lossy(&written.0.lock().expect("a test lock")).into_owned();
    assert!(
        log.contains("first-run setup"),
        "the log holds the setup lines, so it was captured"
    );
    // The assertions name no code: a failure must not print the secret.
    assert!(!log.contains(&code), "the log holds the setup code");
    assert!(
        !log.contains("0123456789abcdef"),
        "the log holds the wrong code"
    );
}
