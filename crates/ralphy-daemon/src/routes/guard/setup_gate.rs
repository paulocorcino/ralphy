//! The setup gate (ADR-0102 D6, D7). While the require-login marker is on, no
//! TOTP seed is armed and the first-run setup is pending, the daemon serves the
//! page, `GET /api/session` and the setup code trade; with a setup cookie, also
//! the setup routes and the Security routes that arm the login. A request with the
//! access token, such as one of a peer, passes to all but the changes of the setup and
//! the login. What the gate serves skips the bind policy: the code or the token is
//! the credential. The gate ends when the seed is armed or the login is off, not when
//! the setup is done.

use std::path::{Path, PathBuf};

use axum::http::{header, StatusCode};
use axum::response::{IntoResponse, Response};
use axum::Json;

use crate::auth::{AuthPolicy, AuthState};
use crate::routes::{now_unix, SetupKey};
use crate::setup;
use crate::wording::{failure_reply, DaemonFailure};

/// Requests the gate serves with no setup cookie, beside the page shell.
const OPEN: &[(&str, &str)] = &[("GET", "/api/session"), ("POST", "/api/setup/code")];

/// Requests the gate serves with a setup cookie. The dismiss is not here: on
/// the gate the setup cannot be ended before the login is armed.
const WITH_SETUP_COOKIE: &[(&str, &str)] = &[
    ("GET", "/api/setup"),
    ("GET", "/api/setup/status"),
    ("GET", "/api/identity"),
    ("POST", "/api/setup/identity"),
    ("POST", "/api/setup/step"),
    ("POST", "/api/setup/finish"),
    ("GET", "/api/security/state"),
    ("POST", "/api/security/totp/enroll"),
    ("POST", "/api/security/totp/confirm"),
    ("POST", "/api/security/password"),
];

/// Whether the setup gate holds for the store `store`. A setup state that
/// cannot be read keeps the gate closed.
pub(crate) fn holds(auth: &AuthState, store: &Path) -> bool {
    if !auth.login_lacks_seed() {
        return false;
    }
    if setup::read_state(store).is_ok_and(|state| state.is_done()) {
        // The console can end the setup while the daemon runs: the seed it armed is read here.
        if let Err(e) = auth.rebuild_in(store) {
            tracing::warn!(error = format!("{e:#}"), "the login is not ready");
        }
    }
    auth.login_lacks_seed()
}

/// What the gate does with a request while it holds.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Verdict {
    /// Served with no bind policy: the setup code, its cookie or the access token is the
    /// credential.
    Admit,
    /// Refused.
    Refuse,
}

/// What the guard needs to apply the setup gate.
#[derive(Clone, Debug)]
pub(crate) struct SetupGate {
    store: PathBuf,
    key: SetupKey,
    daemon_id: Option<String>,
}

impl SetupGate {
    /// The gate of a daemon whose store is `store`; `None` with no store.
    pub(crate) fn new(
        store: Option<PathBuf>,
        key: SetupKey,
        daemon_id: Option<String>,
    ) -> Option<SetupGate> {
        Some(SetupGate {
            store: store?,
            key,
            daemon_id,
        })
    }

    /// What the gate does with `req`; `None` when the gate does not hold.
    pub(crate) fn decide(&self, auth: &AuthState, req: &axum::extract::Request) -> Option<Verdict> {
        if !holds(auth, &self.store) {
            return None;
        }
        let asked = (req.method().as_str(), req.uri().path());
        let admitted = is_page_shell(asked)
            || OPEN.contains(&asked)
            || (!needs_the_setup_code(asked) && carries_the_token(auth, req))
            || (WITH_SETUP_COOKIE.contains(&asked) && self.cookie_valid(auth, req));
        Some(if admitted {
            Verdict::Admit
        } else {
            Verdict::Refuse
        })
    }

    fn cookie_valid(&self, auth: &AuthState, req: &axum::extract::Request) -> bool {
        let cookies = req
            .headers()
            .get(header::COOKIE)
            .and_then(|v| v.to_str().ok());
        self.key.admits(
            self.daemon_id.as_deref(),
            auth.epoch().get(),
            cookies,
            now_unix(),
        )
    }
}

/// Whether the setup code alone opens the request: a setup route, or a change of the login.
/// With no seed armed, a Security route asks for no fresh code, so the token could turn the
/// login off.
fn needs_the_setup_code((method, path): (&str, &str)) -> bool {
    path == "/api/setup"
        || path.starts_with("/api/setup/")
        || (method != "GET" && path.starts_with("/api/security/"))
}

/// Whether `req` has the access token. The policy of a loopback bind asks for none here, so the
/// token of the store decides.
fn carries_the_token(auth: &AuthState, req: &axum::extract::Request) -> bool {
    let header = req.headers().get(header::AUTHORIZATION);
    let given = header.and_then(|v| v.to_str().ok());
    auth.token_now()
        .is_some_and(|token| AuthPolicy::Bearer(token).authorizes(given))
}

/// A GET outside `/api` and `/ws`: the static page.
fn is_page_shell((method, path): (&str, &str)) -> bool {
    method == "GET" && !path.starts_with("/api") && !path.starts_with("/ws")
}

/// The answer to a request the gate refuses.
pub(crate) fn refusal() -> Response {
    let failure = DaemonFailure::SetupCodeRequired.failure(&[]);
    (StatusCode::UNAUTHORIZED, Json(failure_reply(&failure))).into_response()
}
