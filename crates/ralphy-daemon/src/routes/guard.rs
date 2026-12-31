//! The auth guard over the whole axum surface (docs/adr/0032 §4 and
//! amendment): cross-site first, then the current policy, then the session
//! cookie.

use std::sync::Arc;

use axum::extract::State;
use axum::http::{header, StatusCode};
use axum::response::{IntoResponse, Response};

use crate::routes::now_unix;
use crate::{auth, cookie};

mod closed;
pub(crate) mod replace_token;
pub(crate) mod setup_gate;

/// API endpoints reachable WITHOUT a session cookie under a `Session` policy —
/// the SPA's own login gate posts to these before it holds a cookie. Every other
/// `/api/*` and `/ws/*` endpoint stays gated; static UI bytes are served ungated
/// (see [`require_auth`]). `/api/logout` is NOT here (audit F5): it bumps the
/// session epoch for everyone, and a caller with no session has no one to log
/// off — allowlisted, it was an unauthenticated global invalidation. The two
/// neighbor routes serve the login page its list (ADR-0032 amendment, S7).
pub(crate) const LOGIN_ALLOWLIST: &[&str] = &[
    "/api/login",
    "/api/session",
    "/api/neighbor",
    "/api/neighbors",
];

/// Whether the request reached the daemon over https — a TLS-terminating front
/// in between said so with `X-Forwarded-Proto: https` (ADR-0032 audit
/// amendment, F6; measured on dev tunnels 2026-09-21, which also forwards
/// `X-Forwarded-Host`/`X-Real-IP`). Trusting the header is sound because the
/// guard already limits who reaches the daemon to loopback and the declared
/// hosts, so a front is the only party that can set it; a local process that
/// forges it only earns itself a cookie its own plain-http browser will not
/// send back. The first value wins when the front chained several.
pub(crate) fn request_is_https(headers: &header::HeaderMap) -> bool {
    headers
        .get("x-forwarded-proto")
        .and_then(|v| v.to_str().ok())
        .and_then(|v| v.split(',').next())
        .is_some_and(|v| v.trim().eq_ignore_ascii_case("https"))
}

/// Whether a secret, such as the password of a host being added, may come on
/// this request: over https, or from a browser on this computer. A request
/// that names this computer by a network address, or that came through a
/// front over plain http, may have crossed a network in clear text
/// (ADR-0067 §3). A missing `Host` is refused: a browser always sends one.
pub(crate) fn request_may_carry_a_secret(headers: &header::HeaderMap) -> bool {
    if request_is_https(headers) {
        return true;
    }
    let forwarded = [
        "forwarded",
        "x-forwarded-for",
        "x-forwarded-host",
        "x-real-ip",
    ]
    .iter()
    .any(|h| headers.contains_key(*h));
    let loopback = headers
        .get(header::HOST)
        .and_then(|v| v.to_str().ok())
        .map(auth::host_name)
        .is_some_and(|name| {
            name.eq_ignore_ascii_case("localhost")
                || name
                    .parse::<std::net::IpAddr>()
                    .is_ok_and(|ip| ip.is_loopback())
        });
    !forwarded && loopback
}

/// The guard over the whole axum surface. First asks the [`auth::AuthPolicy`]
/// (`Localhost` passes all; `Bearer`, and the machine leg of `Session`, pass a
/// correct `Bearer <token>`). Under a `Session` policy a request with no valid
/// bearer is then checked for a browser session cookie; failing that, a top-level
/// `GET` navigation serves the static SPA (which renders its own login gate) and
/// anything else is `401`. `Localhost`/`Bearer` keep the plain `401`
/// fall-through — fail closed.
#[cfg_attr(
    not(test),
    expect(
        dead_code,
        reason = "the router guards with the setup gate; the unit tests without it"
    )
)]
pub(crate) async fn require_auth(
    State(state): State<Arc<auth::AuthState>>,
    req: axum::extract::Request,
    next: axum::middleware::Next,
) -> Response {
    guard(&state, None, req, next).await
}

/// The state of [`require_auth_with_setup`].
#[derive(Clone, Debug)]
pub(crate) struct GuardState {
    pub(crate) auth: Arc<auth::AuthState>,
    pub(crate) setup: Option<setup_gate::SetupGate>,
}

/// [`require_auth`], with the setup gate before the policy.
pub(crate) async fn require_auth_with_setup(
    State(state): State<GuardState>,
    req: axum::extract::Request,
    next: axum::middleware::Next,
) -> Response {
    guard(&state.auth, state.setup.as_ref(), req, next).await
}

/// What the guard decides before it asks the policy.
enum Early {
    Serve,
    Refuse(Response),
}

/// The decision taken before the policy, if any.
fn early(
    state: &auth::AuthState,
    setup: Option<&setup_gate::SetupGate>,
    req: &axum::extract::Request,
) -> Option<Early> {
    // A file of a preview is asked for by a document with an opaque origin.
    // It sends no cookie, and Firefox sends `Origin: null` on each request
    // (docs/research/html-script-preview-probe-2026-11-15.md). The token in
    // the path is the key, and the route checks it (ADR-0089 D3).
    if is_preview_file(req) {
        let host = req
            .headers()
            .get(header::HOST)
            .and_then(|v| v.to_str().ok());
        if state.host_allowed(host) {
            return Some(Early::Serve);
        }
        return Some(Early::Refuse(StatusCode::FORBIDDEN.into_response()));
    }
    // A document in a frame can navigate that frame to any address of the
    // daemon, and no policy of the document stops it (ADR-0089 D7).
    if framed_navigation_to_data(req) {
        return Some(Early::Refuse(StatusCode::FORBIDDEN.into_response()));
    }
    // Cross-site first, BEFORE the policy: under `Localhost` the policy
    // authorizes everything, so a page the operator merely visits could otherwise
    // drive the whole surface — WS upgrades are not CORS-preflighted (RFC 6455
    // §10.2 makes the origin check the server's job) and a form POST is
    // CORS-simple. Refusing here covers every route and every upgrade at once.
    if cross_site_refused(state, req.headers()) {
        let refused = (StatusCode::FORBIDDEN, "cross-origin request refused").into_response();
        return Some(Early::Refuse(refused));
    }
    // Until the seed is armed only the setup passes, and it skips the bind
    // policy: a fresh shared host has no way to give the browser the bearer
    // (ADR-0102 D6, amendment of 2026-12-12).
    match setup.and_then(|gate| gate.decide(state, req)) {
        Some(setup_gate::Verdict::Admit) => Some(Early::Serve),
        Some(setup_gate::Verdict::Refuse) => Some(Early::Refuse(setup_gate::refusal())),
        None => None,
    }
}

async fn guard(
    state: &Arc<auth::AuthState>,
    setup: Option<&setup_gate::SetupGate>,
    mut req: axum::extract::Request,
    next: axum::middleware::Next,
) -> Response {
    // Before every other rule: some of them serve a request that no policy authorized.
    if state.is_closed() {
        return closed::refusal();
    }
    match early(state, setup, &req) {
        Some(Early::Serve) => return next.run(req).await,
        Some(Early::Refuse(refused)) => return refused,
        None => {}
    }
    // Read the CURRENT policy: a security toggle may have swapped it since boot
    // (ADR-0032 amendment §A). The clone is cheap (`Session` is `Arc`); the lock
    // is released before any `.await`.
    let policy = state.policy();
    let header = req
        .headers()
        .get(header::AUTHORIZATION)
        .and_then(|v| v.to_str().ok());
    if policy.authorizes(header) {
        return next.run(req).await;
    }
    if !matches!(policy, auth::AuthPolicy::Session(_)) {
        return (StatusCode::UNAUTHORIZED, "missing or invalid bearer token").into_response();
    }
    let now = now_unix();
    if let Some(login) = state.cookie_login(cookie_of(&req), now) {
        if replace_token::starts_with(state, req.headers()) {
            replace_token::run(state, login).await;
        }
        // The handler learns which login sent the request.
        req.extensions_mut().insert(login);
        return run_with_renewed_cookie(state, req, now, next).await;
    }
    if ungated_without_session(&req) {
        return next.run(req).await;
    }
    (StatusCode::UNAUTHORIZED, "login required").into_response()
}

/// The values of `Sec-Fetch-Dest` that a navigation inside a page sends.
const FRAME_DESTINATIONS: &[&str] = &["iframe", "frame", "embed", "object", "fencedframe"];

/// Whether a frame navigates to a data endpoint (`/api`, `/ws`). The page
/// reads those with `fetch` and a socket, never by a navigation.
fn framed_navigation_to_data(req: &axum::extract::Request) -> bool {
    let path = req.uri().path();
    (path.starts_with("/api") || path.starts_with("/ws"))
        && req
            .headers()
            .get("sec-fetch-dest")
            .and_then(|v| v.to_str().ok())
            .is_some_and(|dest| FRAME_DESTINATIONS.contains(&dest))
}

/// Whether the request reads a file of a preview: a GET under `/preview/`.
fn is_preview_file(req: &axum::extract::Request) -> bool {
    req.method() == axum::http::Method::GET && req.uri().path().starts_with("/preview/")
}

/// Whether the request comes from a page of another site, or names a host
/// this daemon does not answer on.
fn cross_site_refused(state: &auth::AuthState, headers: &header::HeaderMap) -> bool {
    let named = |name: &str| headers.get(name).and_then(|v| v.to_str().ok());
    let host = named("host");
    let forwarded = named("x-forwarded-host").and_then(|v| v.split(',').next());
    let front = auth::Front {
        host: forwarded.map(str::trim).or(host),
        https: request_is_https(headers),
    };
    !state.own_origin(named("origin"), &front) || !state.host_allowed(host)
}

/// The `Cookie` header of the request, when it is text.
fn cookie_of(req: &axum::extract::Request) -> Option<&str> {
    req.headers()
        .get(header::COOKIE)
        .and_then(|v| v.to_str().ok())
}

/// Serve a request whose session cookie is valid, and set the cookie again when activity moved
/// its idle limit far enough, or when another token signs it now.
async fn run_with_renewed_cookie(
    state: &auth::AuthState,
    req: axum::extract::Request,
    now: u64,
    next: axum::middleware::Next,
) -> Response {
    // `Secure` follows the request's own scheme, as at login — the two
    // must agree for one session.
    let secure = request_is_https(req.headers());
    let sent = cookie_of(&req).map(str::to_owned);
    let mut resp = next.run(req).await;
    // After the handler: the token may have been replaced while it ran, and a cookie of the old
    // one would take the place of the new cookie in the browser.
    if let Some((value, kind)) = state.renewed_cookie(sent.as_deref(), now) {
        let name = &state.cookie_names().session;
        let set_cookie = cookie::set_cookie_value_with(name, &value, kind, secure);
        if let Ok(v) = header::HeaderValue::from_str(&set_cookie) {
            resp.headers_mut().append(header::SET_COOKIE, v);
        }
    }
    resp
}

/// Whether a request with no session is served under a `Session` policy: a
/// login endpoint, or the workbench shell.
fn ungated_without_session(req: &axum::extract::Request) -> bool {
    let path = req.uri().path();
    if LOGIN_ALLOWLIST.contains(&path) {
        return true;
    }
    // The workbench shell is non-secret static bytes: a GET for any non-`/api`,
    // non-`/ws` path is served without a cookie so the SPA can render its own
    // opaque login gate. Every DATA endpoint (`/api/*` except the allowlist,
    // `/ws/*`) stays gated — the SPA can show nothing until `/api/login`
    // succeeds. API/WS/other verbs fail closed with 401.
    req.method() == axum::http::Method::GET && !path.starts_with("/api") && !path.starts_with("/ws")
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_secret_over_plain_http_comes_only_from_this_computer() {
        let carries = |host: &'static str| {
            let host = (header::HOST, header::HeaderValue::from_static(host));
            request_may_carry_a_secret(&header::HeaderMap::from_iter([host]))
        };
        assert!(carries("127.0.0.1:7257"));
        assert!(!carries("192.168.0.10:7257"));
    }

    /// Each path here is served with no login in some other policy.
    #[tokio::test]
    async fn a_closed_policy_serves_nothing() {
        use tower::ServiceExt;
        let auth = auth::AuthState::fixed(
            auth::AuthPolicy::Closed,
            crate::epoch::SessionEpoch::in_memory_detached(),
        );
        let app = axum::Router::new()
            .fallback(|| async { "served" })
            .layer(axum::middleware::from_fn_with_state(auth, require_auth));
        let paths = LOGIN_ALLOWLIST.iter().chain(&[
            "/",
            "/wb.js",
            "/preview/x/a.html",
            "/api/about",
            "/api/setup/code",
            "/ws",
        ]);
        for path in paths {
            for bearer in ["", "Bearer ", "Bearer token"] {
                let request = axum::http::Request::get(*path)
                    .header(header::HOST, "127.0.0.1:7257")
                    .header(header::AUTHORIZATION, bearer)
                    .body(axum::body::Body::empty())
                    .unwrap();
                let reply = app.clone().oneshot(request).await.unwrap();
                assert_eq!(reply.status(), StatusCode::SERVICE_UNAVAILABLE, "{path}");
                assert!(reply.headers().contains_key(header::RETRY_AFTER));
            }
        }
    }
}
