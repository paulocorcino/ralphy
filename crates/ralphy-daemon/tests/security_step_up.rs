//! Step-up on the operations that LOWER the auth posture (security audit
//! 2026-09-21, F2; ADR-0032 amendment E): with a live TOTP seed armed, `token/
//! remint`, `require-login enable=false` and `totp/revoke` demand a fresh code
//! with the login's anti-replay and throttle; with a password enrolled,
//! `/api/security/password` demands the current one and a body with no
//! `password` field never clears it. With nothing armed every one of them stays
//! frictionless (bootstrap). A new authenticator app over a live one costs a
//! code of the live one, and the state says when the removal shuts the browser
//! out. Drives the `Router` in-process via `oneshot`, like
//! `tests/security_routes.rs`.
//!
//! SOLE env-setter in its file: `RALPHY_DAEMON_DIR` is process-global, so this
//! env-setting test must be alone in its file (no intra-process race).
#![expect(
    clippy::tests_outside_test_module,
    reason = "an integration test crate is the test module"
)]
#![expect(
    clippy::disallowed_methods,
    reason = "nextest runs each test in its own process, so a test may change its environment"
)]

use std::path::PathBuf;
use std::sync::Arc;
use std::time::{Instant, SystemTime, UNIX_EPOCH};

use axum::body::Body;
use axum::http::{header, Request, StatusCode};
use hmac::{Hmac, Mac};
use http_body_util::BodyExt;
use ralphy_daemon::auth::AuthState;
use ralphy_daemon::epoch::SessionEpoch;
use ralphy_daemon::router;
use sha1::Sha1;
use tower::ServiceExt;

/// The RFC 6238 test-vector seed, armed directly (a confirmed enrolment).
const SEED: &[u8] = b"12345678901234567890";

/// One router per call (`oneshot` consumes it); one SHARED `AuthState` so the
/// throttle and the last-consumed step persist across calls the way they do in
/// a running daemon. Localhost policy so `require_auth` passes and the
/// handlers run — the step-up is what is under test, not the gate.
fn app(state: &Arc<AuthState>) -> axum::Router {
    let (tx, rx) = tokio::sync::watch::channel(false);
    let _kept = Box::leak(Box::new(tx));
    router(
        None,
        PathBuf::from("does-not-exist"),
        PathBuf::from("does-not-exist"),
        ralphy_daemon::StorePaths::default(),
        Instant::now(),
        rx,
        Arc::clone(state),
    )
}

async fn body_string(resp: axum::response::Response) -> String {
    let bytes = resp
        .into_body()
        .collect()
        .await
        .expect("read the response body")
        .to_bytes();
    String::from_utf8_lossy(&bytes).into_owned()
}

fn get(path: &str) -> Request<Body> {
    Request::builder()
        .uri(path)
        .body(Body::empty())
        .expect("build the request")
}

fn post_form(path: &str, body: String) -> Request<Body> {
    Request::builder()
        .method("POST")
        .uri(path)
        .header(header::CONTENT_TYPE, "application/x-www-form-urlencoded")
        .body(Body::from(body))
        .expect("build the request")
}

/// The current RFC 6238 code for `SEED`, computed here rather than through the
/// crate (`Seed::code_at` is `pub(crate)` on purpose — the integration test
/// must not widen the public API to compute a code). `offset` steps of 30 s
/// away from now, for the replay case.
fn code(offset: i64) -> String {
    code_of(SEED, offset)
}

fn code_of(seed: &[u8], offset: i64) -> String {
    let now = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .expect("read the system clock")
        .as_secs();
    let counter = (now / 30).cast_signed() + offset;
    let mut mac = Hmac::<Sha1>::new_from_slice(seed).expect("key the HMAC");
    mac.update(&counter.cast_unsigned().to_be_bytes());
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

fn arm_seed(dir: &std::path::Path) {
    ralphy_daemon::totp::save_seed_to(
        &ralphy_daemon::totp::Seed::from_bytes(SEED.to_vec()),
        &ralphy_daemon::totp::seed_path_in(dir),
    )
    .expect("save the test seed");
}

fn seed_armed(dir: &std::path::Path) -> bool {
    ralphy_daemon::totp::load_seed_from(&ralphy_daemon::totp::seed_path_in(dir))
        .expect("load the test seed")
        .is_some()
}

/// The raw `daemon-password` record, or `None` when no password is enrolled.
/// Comparing records is how the test tells "the old hash stands" without
/// paying a PBKDF2 verify (1.3 M iterations, seconds each in a debug build).
fn password_record(dir: &std::path::Path) -> Option<String> {
    std::fs::read_to_string(ralphy_daemon::password::password_path_in(dir)).ok()
}

/// The stored record of "first" at 1000 iterations, computed once.
const FIRST_RECORD: &str = "pbkdf2-sha1$1000$BwcHBwcHBwcHBwcHBwcHBw==$I/aXUH6oSEFKiAJO3Q4VB3Z2jYw=";
/// The stored record of "second" at 1000 iterations, computed once.
const SECOND_RECORD: &str =
    "pbkdf2-sha1$1000$BwcHBwcHBwcHBwcHBwcHBw==$TxNT1Eg86MRGTsjzGU+KhHw1jj8=";

/// Enrol a password by writing its low-count `pbkdf2-sha1` record. The record
/// carries its own count and `verify` honours it (ADR-0032 amendment §D), so
/// the route's verifies cost microseconds. The route's own `hash_password`
/// still runs at the real count.
fn enrol_cheap_password(dir: &std::path::Path, record: &str) {
    std::fs::write(ralphy_daemon::password::password_path_in(dir), record)
        .expect("write the password record");
}

#[tokio::test]
async fn posture_downgrades_cost_a_fresh_factor_once_one_is_armed() {
    let dir = tempfile::tempdir().unwrap();
    // Sole test in this file → no intra-process env race.
    std::env::set_var("RALPHY_DAEMON_DIR", dir.path());
    let state = AuthState::localhost();

    nothing_armed_every_downgrade_is_free(&state, &dir).await;
    a_password_change_costs_the_current_one(&state, &dir).await;
    an_armed_seed_costs_a_fresh_code(&state, &dir).await;
    lowering_the_gate_costs_the_next_code(&state, &dir).await;
    failures_lock_the_step_up_out(&state, &dir).await;

    a_new_app_over_a_live_one_costs_a_code_of_the_live_one().await;
    the_state_says_when_removing_the_app_shuts_the_browser_out().await;

    std::env::remove_var("RALPHY_DAEMON_DIR");
}

/// Runs last, on its own store: it spends a code of its own.
async fn a_new_app_over_a_live_one_costs_a_code_of_the_live_one() {
    const NEW_SEED: &[u8] = b"09876543210987654321";
    let dir = tempfile::tempdir().expect("make the store folder");
    std::env::set_var("RALPHY_DAEMON_DIR", dir.path());
    let state = AuthState::localhost();
    let live = ralphy_daemon::totp::seed_path_in(dir.path());
    arm_seed(dir.path());
    ralphy_daemon::totp::save_seed_to(
        &ralphy_daemon::totp::Seed::from_bytes(NEW_SEED.to_vec()),
        &ralphy_daemon::totp::pending_seed_path_in(dir.path()),
    )
    .expect("save the pending seed");
    let live_secret = || {
        ralphy_daemon::totp::load_seed_from(&live)
            .expect("load the live seed")
            .map(|seed| seed.secret_base32())
    };
    let before = live_secret();

    let new_code = code_of(NEW_SEED, 0);
    for current in ["", "&current=000000"] {
        let resp = app(&state)
            .oneshot(post_form(
                "/api/security/totp/confirm",
                format!("code={new_code}{current}"),
            ))
            .await
            .unwrap();
        assert_eq!(resp.status(), StatusCode::UNAUTHORIZED, "{current:?}");
        assert_eq!(live_secret(), before, "the live app stands: {current:?}");
    }

    let resp = app(&state)
        .oneshot(post_form(
            "/api/security/totp/confirm",
            format!("code={}&current={}", code_of(NEW_SEED, 0), code(0)),
        ))
        .await
        .unwrap();
    assert_eq!(resp.status(), StatusCode::OK);
    assert!(body_string(resp).await.contains("\"confirmed\":true"));
    assert_ne!(live_secret(), before, "the new app is the live one");
}

/// What the state says before the removal is what a browser with no token meets after it.
async fn the_state_says_when_removing_the_app_shuts_the_browser_out() {
    // (the bind, the token required on loopback, whether the browser is shut out)
    for (bind, require_token, shut_out) in [
        ("100.64.0.1:7257", false, true),
        ("127.0.0.1:7257", true, true),
        ("127.0.0.1:7257", false, false),
    ] {
        let dir = tempfile::tempdir().expect("make the store folder");
        std::env::set_var("RALPHY_DAEMON_DIR", dir.path());
        arm_seed(dir.path());
        ralphy_daemon::auth::save_token_to("tok", &ralphy_daemon::auth::token_path_in(dir.path()))
            .expect("save the token");
        ralphy_daemon::auth::set_require_login_in(dir.path(), true).expect("turn the login on");
        ralphy_daemon::auth::set_require_token_in(dir.path(), require_token)
            .expect("set the marker");
        let bound = bind.parse().expect("a valid address");
        let epoch = SessionEpoch::in_memory_detached();
        let state = AuthState::boot(bound, None, epoch, &[], None).expect("boot the daemon");
        assert_eq!(state.policy().name(), "session", "{bind} {require_token}");

        let with_token = |mut req: Request<Body>| {
            let bearer = header::HeaderValue::from_static("Bearer tok");
            req.headers_mut().insert(header::AUTHORIZATION, bearer);
            req
        };
        let ask = with_token(get("/api/security/state"));
        let resp = app(&state).oneshot(ask).await.unwrap();
        let reply: serde_json::Value =
            serde_json::from_str(&body_string(resp).await).expect("the state is JSON");
        let said = reply.get("app_removal_locks_out");
        assert_eq!(said, Some(&shut_out.into()), "{bind}: {reply}");

        let remove = post_form("/api/security/totp/revoke", format!("code={}", code(0)));
        let resp = app(&state).oneshot(with_token(remove)).await.unwrap();
        assert_eq!(resp.status(), StatusCode::OK, "{bind} {require_token}");
        let page = app(&state).oneshot(get("/api/session")).await.unwrap();
        let refused = page.status() == StatusCode::UNAUTHORIZED;
        assert_eq!(refused, shut_out, "{bind} {require_token}");
    }
}

/// With nothing armed, every downgrade is free.
async fn nothing_armed_every_downgrade_is_free(state: &Arc<AuthState>, dir: &tempfile::TempDir) {
    // ── nothing armed: every downgrade is free (bootstrap) ────────────────
    let resp = app(state)
        .oneshot(post_form("/api/security/token/remint", String::new()))
        .await
        .unwrap();
    assert_eq!(resp.status(), StatusCode::OK, "remint with no seed is free");
    let resp = app(state)
        .oneshot(post_form("/api/security/totp/revoke", String::new()))
        .await
        .unwrap();
    assert_eq!(resp.status(), StatusCode::OK, "revoke with no seed is free");
    let resp = app(state)
        .oneshot(post_form("/api/security/password", "password=first".into()))
        .await
        .unwrap();
    assert_eq!(resp.status(), StatusCode::OK, "first-time set is free");
    let record = password_record(dir.path()).unwrap_or_default();
    assert!(
        record.starts_with("pbkdf2-sha1$1300000$"),
        "the set route hashes at the production count: {record}"
    );
}

/// With a password enrolled, a change or a clear costs the current one.
async fn a_password_change_costs_the_current_one(state: &Arc<AuthState>, dir: &tempfile::TempDir) {
    // ── password enrolled: changing or clearing costs the current one ─────
    enrol_cheap_password(dir.path(), FIRST_RECORD);
    let enrolled = password_record(dir.path());
    let resp = app(state)
        .oneshot(post_form(
            "/api/security/password",
            "password=second".into(),
        ))
        .await
        .unwrap();
    assert_eq!(
        resp.status(),
        StatusCode::UNAUTHORIZED,
        "change without `current` is refused"
    );
    assert_eq!(password_record(dir.path()), enrolled, "the old hash stands");
    let resp = app(state)
        .oneshot(post_form(
            "/api/security/password",
            "password=second&current=wrong".into(),
        ))
        .await
        .unwrap();
    assert_eq!(resp.status(), StatusCode::UNAUTHORIZED, "wrong `current`");
    assert_eq!(password_record(dir.path()), enrolled);
    // A body with NO password field is the clear-by-omission the audit found:
    // it is a 400 now, and the factor survives it.
    let resp = app(state)
        .oneshot(post_form("/api/security/password", "current=first".into()))
        .await
        .unwrap();
    assert_eq!(
        resp.status(),
        StatusCode::BAD_REQUEST,
        "absent field is not a clear"
    );
    assert_eq!(password_record(dir.path()), enrolled);
    let resp = app(state)
        .oneshot(post_form(
            "/api/security/password",
            "password=second&current=first".into(),
        ))
        .await
        .unwrap();
    assert_eq!(resp.status(), StatusCode::OK, "right `current` changes it");
    let changed = password_record(dir.path());
    assert!(changed.is_some() && changed != enrolled, "a new record");
    // Cheap again for the clear's verify — same password, low count.
    enrol_cheap_password(dir.path(), SECOND_RECORD);
    // An EMPTY password with the current one is the explicit clear.
    let resp = app(state)
        .oneshot(post_form(
            "/api/security/password",
            "password=&current=second".into(),
        ))
        .await
        .unwrap();
    assert_eq!(resp.status(), StatusCode::OK);
    assert!(
        body_string(resp).await.contains("\"password_set\":false"),
        "explicit clear with the current password"
    );
    assert_eq!(password_record(dir.path()), None, "the record is gone");
}

/// With a seed armed, remint and revoke cost a fresh code, used once.
async fn an_armed_seed_costs_a_fresh_code(state: &Arc<AuthState>, dir: &tempfile::TempDir) {
    // ── seed armed: remint / require-login off / revoke cost a code ───────
    // The require-login flag stays OFF on disk until the disable case: every
    // successful mutation rebuilds the live policy from disk (amendment §A),
    // and with the flag on that is the `Session` gate these cookie-less
    // requests would hit — the guard, not the step-up under test.
    arm_seed(dir.path());

    let resp = app(state)
        .oneshot(post_form("/api/security/token/remint", String::new()))
        .await
        .unwrap();
    assert_eq!(
        resp.status(),
        StatusCode::UNAUTHORIZED,
        "remint without a code"
    );
    let resp = app(state)
        .oneshot(post_form(
            "/api/security/token/remint",
            "code=000000".into(),
        ))
        .await
        .unwrap();
    assert_eq!(
        resp.status(),
        StatusCode::UNAUTHORIZED,
        "remint with a wrong code"
    );
    let resp = app(state)
        .oneshot(post_form("/api/security/totp/revoke", String::new()))
        .await
        .unwrap();
    assert_eq!(
        resp.status(),
        StatusCode::UNAUTHORIZED,
        "revoke without a code"
    );
    assert!(seed_armed(dir.path()), "the seed survives");

    // A fresh code passes, and the SAME code is a replay right after.
    let fresh = code(0);
    let resp = app(state)
        .oneshot(post_form(
            "/api/security/token/remint",
            format!("code={fresh}"),
        ))
        .await
        .unwrap();
    assert_eq!(
        resp.status(),
        StatusCode::OK,
        "remint with the current code"
    );
    assert!(body_string(resp).await.contains("\"reminted\":true"));
    let resp = app(state)
        .oneshot(post_form(
            "/api/security/totp/revoke",
            format!("code={fresh}"),
        ))
        .await
        .unwrap();
    assert_eq!(
        resp.status(),
        StatusCode::UNAUTHORIZED,
        "a consumed step is a replay (amendment §D), on step-up as on login"
    );
    assert!(seed_armed(dir.path()), "the seed survives the replay");
}

/// Turning require-login off costs a code newer than the last one.
async fn lowering_the_gate_costs_the_next_code(state: &Arc<AuthState>, dir: &tempfile::TempDir) {
    // Lowering the gate: the flag goes on (disk only — no rebuild happened, the
    // live policy is still open), a code-less disable leaves it on, and the
    // NEXT step lifts it — the anti-replay is strictly-newer, not
    // one-per-window.
    ralphy_daemon::auth::set_require_login_in(dir.path(), true).expect("turn require-login on");
    let resp = app(state)
        .oneshot(post_form(
            "/api/security/require-login",
            "enable=false".into(),
        ))
        .await
        .unwrap();
    assert_eq!(
        resp.status(),
        StatusCode::UNAUTHORIZED,
        "disable without a code"
    );
    assert!(
        ralphy_daemon::auth::require_login_enabled_in(dir.path()),
        "the gate stays on"
    );
    let next = code(1);
    let resp = app(state)
        .oneshot(post_form(
            "/api/security/require-login",
            format!("enable=false&code={next}"),
        ))
        .await
        .unwrap();
    assert_eq!(resp.status(), StatusCode::OK, "disable with a fresh code");
    assert!(!ralphy_daemon::auth::require_login_enabled_in(dir.path()));
}

/// Five failed codes lock the step-up out; turning the gate on stays free.
async fn failures_lock_the_step_up_out(state: &Arc<AuthState>, dir: &tempfile::TempDir) {
    // ── the throttle: a stolen session cannot brute-force the six digits ──
    // A success resets the counter (the disable above did), so five fresh
    // failures reach the threshold and the next attempt — even with a valid
    // code — is 429 with Retry-After.
    for _ in 0..5 {
        let resp = app(state)
            .oneshot(post_form("/api/security/totp/revoke", "code=000000".into()))
            .await
            .unwrap();
        assert_eq!(resp.status(), StatusCode::UNAUTHORIZED);
    }
    let resp = app(state)
        .oneshot(post_form(
            "/api/security/totp/revoke",
            format!("code={}", code(2)),
        ))
        .await
        .unwrap();
    assert_eq!(resp.status(), StatusCode::TOO_MANY_REQUESTS, "locked out");
    assert!(
        resp.headers().get(header::RETRY_AFTER).is_some(),
        "429 carries Retry-After"
    );
    assert!(seed_armed(dir.path()), "the seed survives the lockout");

    // Turning the gate ON never costs a code — not a downgrade, and it is how
    // the operator bootstraps — so the lockout does not touch it either. Last,
    // because it flips the live policy to `Session`.
    let resp = app(state)
        .oneshot(post_form(
            "/api/security/require-login",
            "enable=true".into(),
        ))
        .await
        .unwrap();
    assert_eq!(resp.status(), StatusCode::OK, "enable stays free");
    assert!(ralphy_daemon::auth::require_login_enabled_in(dir.path()));
}
