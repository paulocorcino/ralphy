//! The first-run setup routes over a real store (ADR-0102 D5, D12): the setup
//! code is traded once for a setup cookie, under every bind policy, and never
//! reaches a log. Each store is a temp dir; no test sets an env var.
#![expect(
    clippy::tests_outside_test_module,
    reason = "an integration test crate is the test module"
)]

use std::sync::Arc;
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

#[path = "../support/golden.rs"]
mod golden;

mod code_trade;
mod log_capture;
mod routes;

const TOKEN: &str = "setup-test-token";

/// The bind policies a setup route sits behind.
#[derive(Clone, Copy, Debug)]
enum Policy {
    Localhost,
    Bearer,
    Session,
}

/// How a request reached the daemon.
#[derive(Clone, Copy)]
enum Scheme {
    Http,
    Https,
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
        self.send_over(Scheme::Http, method, path, body, setup_cookie)
            .await
    }

    /// `send`, as a front that ends `scheme` forwards it.
    async fn send_over(
        &self,
        scheme: Scheme,
        method: &str,
        path: &str,
        body: &str,
        setup_cookie: Option<&str>,
    ) -> Response<Body> {
        let mut req = Request::builder()
            .method(method)
            .uri(path)
            .header(header::CONTENT_TYPE, "application/x-www-form-urlencoded");
        if let Scheme::Https = scheme {
            req = req.header("x-forwarded-proto", "https");
        }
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
