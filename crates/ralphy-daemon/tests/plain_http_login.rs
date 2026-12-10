//! A login over plain http on the network declares the risk: `GET /api/session`
//! says `plain_http`, and a login there that asks to be kept signed in gets the
//! standard session (ADR-0032 amendment 2026-11-30, S6). Drives the router in
//! process via `oneshot`, under a `Session` policy on a wildcard bind.
//!
//! Every test sets `RALPHY_DAEMON_DIR` to the same per-process directory, and
//! nextest runs each test in its own process, so no two values race.
#![expect(
    clippy::tests_outside_test_module,
    reason = "an integration test crate is the test module"
)]
#![expect(
    clippy::disallowed_methods,
    reason = "nextest runs each test in its own process, so a test may change its environment"
)]

use std::path::PathBuf;
use std::sync::OnceLock;
use std::time::{Instant, SystemTime, UNIX_EPOCH};

use axum::body::Body;
use axum::http::{header, Request, StatusCode};
use hmac::{Hmac, Mac};
use http_body_util::BodyExt;
use ralphy_daemon::auth::AuthState;
use ralphy_daemon::cookie::{REMEMBERED_IDLE_TTL_SECS, SESSION_IDLE_TTL_SECS};
use ralphy_daemon::epoch::SessionEpoch;
use ralphy_daemon::router;
use sha1::Sha1;
use tower::ServiceExt;

const TOKEN: &str = "pl41n-http-token";
/// The RFC 6238 test-vector seed, armed directly.
const SEED: &[u8] = b"12345678901234567890";
const NETWORK: &str = "10.1.1.50:7257";
const LOOPBACK: &str = "127.0.0.1:7257";

/// The store of this process, with the seed armed, named by `RALPHY_DAEMON_DIR`.
fn store() -> &'static tempfile::TempDir {
    static DIR: OnceLock<tempfile::TempDir> = OnceLock::new();
    DIR.get_or_init(|| {
        let dir = tempfile::tempdir().expect("a temp store");
        std::env::set_var("RALPHY_DAEMON_DIR", dir.path());
        ralphy_daemon::totp::save_seed_to(
            &ralphy_daemon::totp::Seed::from_bytes(SEED.to_vec()),
            &ralphy_daemon::totp::seed_path_in(dir.path()),
        )
        .expect("save the test seed");
        dir
    })
}

/// A router on a wildcard bind that also answers on the network address.
fn app() -> axum::Router {
    store();
    let (tx, rx) = tokio::sync::watch::channel(false);
    let _kept = Box::leak(Box::new(tx));
    let auth = AuthState::boot(
        "0.0.0.0:7257".parse().expect("a valid bound address"),
        Some(TOKEN.to_owned()),
        SessionEpoch::in_memory_detached(),
        &["10.1.1.50".to_owned()],
        None,
    )
    .expect("a bind with a token must boot");
    assert_eq!(auth.policy().name(), "session", "the seed arms the login");
    router(
        None,
        PathBuf::from("does-not-exist"),
        PathBuf::from("does-not-exist"),
        ralphy_daemon::StorePaths::default(),
        Instant::now(),
        rx,
        auth,
    )
}

/// The current RFC 6238 code for `SEED` (`Seed::code_at` is not public).
fn code() -> String {
    let now = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .expect("read the system clock")
        .as_secs();
    let mut mac = Hmac::<Sha1>::new_from_slice(SEED).expect("key the HMAC");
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

/// The `plain_http` field of `GET /api/session` for a request on `host`.
async fn plain_http(host: &str, forwarded_proto: Option<&str>) -> bool {
    let mut req = Request::builder()
        .uri("/api/session")
        .header(header::HOST, host);
    if let Some(proto) = forwarded_proto {
        req = req.header("x-forwarded-proto", proto);
    }
    let resp = app()
        .oneshot(req.body(Body::empty()).expect("build the request"))
        .await
        .expect("the router must answer");
    assert_eq!(resp.status(), StatusCode::OK);
    let bytes = resp
        .into_body()
        .collect()
        .await
        .expect("read the body")
        .to_bytes();
    let reply: serde_json::Value = serde_json::from_slice(&bytes).expect("a JSON reply");
    reply
        .get("plain_http")
        .and_then(serde_json::Value::as_bool)
        .expect("the reply always has plain_http")
}

/// The `Max-Age` of the cookie a login with `remember=true` on `host` gets.
async fn remembered_login_max_age(host: &str) -> u64 {
    let resp = app()
        .oneshot(
            Request::builder()
                .method("POST")
                .uri("/api/login")
                .header(header::HOST, host)
                .header(header::CONTENT_TYPE, "application/x-www-form-urlencoded")
                .body(Body::from(format!("code={}&remember=true", code())))
                .expect("build the request"),
        )
        .await
        .expect("the router must answer");
    assert_eq!(resp.status(), StatusCode::OK, "the login is accepted");
    let set_cookie = resp
        .headers()
        .get(header::SET_COOKIE)
        .and_then(|v| v.to_str().ok())
        .expect("a Set-Cookie header");
    set_cookie
        .split(';')
        .find_map(|part| part.trim().strip_prefix("Max-Age="))
        .and_then(|v| v.parse().ok())
        .expect("the cookie has a Max-Age")
}

#[tokio::test]
async fn the_session_reply_flags_plain_http_on_the_network() {
    assert!(plain_http(NETWORK, None).await);
}

#[tokio::test]
async fn an_https_request_is_not_plain_http() {
    assert!(!plain_http(NETWORK, Some("https")).await);
}

#[tokio::test]
async fn a_loopback_request_is_not_plain_http() {
    assert!(!plain_http(LOOPBACK, None).await);
}

#[tokio::test]
async fn a_plain_http_login_gets_the_standard_session() {
    assert_eq!(
        remembered_login_max_age(NETWORK).await,
        SESSION_IDLE_TTL_SECS
    );
}

#[tokio::test]
async fn a_loopback_login_keeps_keep_me_signed_in() {
    assert_eq!(
        remembered_login_max_age(LOOPBACK).await,
        REMEMBERED_IDLE_TTL_SECS
    );
}
