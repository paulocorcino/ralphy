//! `GET /api/quota` answers at once and starts the read it needs. The `ralphy`
//! command is faked: `RALPHY_EXE_OVERRIDE` names `command_test_child`, set
//! before the router is built, and its `quota read` arm prints
//! `RALPHY_TEST_QUOTA_LINE` after `RALPHY_TEST_SLEEP_MS`. No vendor CLI runs.
#![expect(
    clippy::tests_outside_test_module,
    reason = "an integration test crate is the test module"
)]
#![expect(
    clippy::disallowed_methods,
    reason = "nextest runs each test in its own process, so a test may change its environment"
)]

use std::path::Path;
use std::time::{Duration, Instant};

use axum::body::Body;
use axum::http::{Request, StatusCode};
use http_body_util::BodyExt;
use ralphy_daemon::router;
use tower::ServiceExt;

/// A Codex reading as `ralphy quota read codex --format json` prints it.
const CODEX_LINE: &str = concat!(
    r#"{"status":"ok","agent":"codex","limits":["#,
    r#"{"group":null,"window":"weekly","minutes":10080,"used_percent":40.0,"#,
    r#""resets_at":"2026-12-17T10:00:00Z"}]}"#
);

/// A router whose store is `store`, with `command_test_child` as `ralphy`.
fn app(store: &Path, sleep_ms: u64) -> axum::Router {
    std::env::set_var(
        "RALPHY_EXE_OVERRIDE",
        env!("CARGO_BIN_EXE_command_test_child"),
    );
    std::env::set_var("RALPHY_TEST_QUOTA_LINE", CODEX_LINE);
    std::env::set_var("RALPHY_TEST_SLEEP_MS", sleep_ms.to_string());
    let (tx, rx) = tokio::sync::watch::channel(false);
    let _kept = Box::leak(Box::new(tx));
    router(
        None,
        store.join("repos.toml"),
        store.join("usage"),
        ralphy_daemon::StorePaths::default(),
        Instant::now(),
        rx,
        ralphy_daemon::auth::AuthState::localhost(),
    )
}

/// The Codex entry of `GET /api/quota?local=1`.
async fn codex(app: &axum::Router) -> serde_json::Value {
    let request = Request::builder()
        .uri("/api/quota?local=1")
        .body(Body::empty())
        .expect("a request");
    let response = app.clone().oneshot(request).await.expect("an answer");
    assert_eq!(response.status(), StatusCode::OK);
    let body = response
        .into_body()
        .collect()
        .await
        .expect("a body")
        .to_bytes();
    let reply: serde_json::Value = serde_json::from_slice(&body).expect("a JSON reply");
    let entry = reply
        .get("agents")
        .and_then(serde_json::Value::as_array)
        .and_then(|agents| {
            agents
                .iter()
                .find(|a| a.get("agent") == Some(&"codex".into()))
        })
        .cloned()
        .unwrap_or_default();
    assert!(entry.is_object(), "no Codex in {reply}");
    entry
}

/// Ask again until `done` holds for the Codex entry.
async fn codex_once(app: &axum::Router, done: fn(&serde_json::Value) -> bool) -> serde_json::Value {
    let deadline = Instant::now() + Duration::from_secs(30);
    loop {
        let entry = codex(app).await;
        if done(&entry) || Instant::now() > deadline {
            return entry;
        }
        tokio::time::sleep(Duration::from_millis(50)).await;
    }
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn the_quota_route_answers_while_a_read_out_is_blocked() {
    let store = tempfile::tempdir().expect("a temp store");
    let app = app(store.path(), 10_000);

    let asked = Instant::now();
    let entry = tokio::time::timeout(Duration::from_secs(1), codex(&app))
        .await
        .expect("the route answers within 1 s");
    let answered_in = asked.elapsed();
    // The read ends before the store is removed: its folder is the child's cwd.
    let ended = codex_once(&app, |e| e["reading_now"] == false).await;

    assert_eq!(entry["reading_now"], true, "{entry}");
    assert!(answered_in < Duration::from_secs(1), "{answered_in:?}");
    assert_eq!(ended["reading_now"], false, "the read ends: {ended}");
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn a_quota_request_starts_the_first_read() {
    let store = tempfile::tempdir().expect("a temp store");
    let app = app(store.path(), 0);

    let first = codex(&app).await;
    let later = codex_once(&app, |e| !e["reading"].is_null()).await;

    assert_eq!(
        first["reading_now"], true,
        "the first request starts a read: {first}"
    );
    assert_eq!(later["reading"]["ring"]["percent"], 40, "{later}");
    assert_eq!(
        later["reading"]["limits"][0]["used_percent"], 40.0,
        "{later}"
    );
}
