//! After a daemon start, an Always on agent console runs with no page open,
//! and a free console that an older build marked does not (ADR-0083 D13).

use std::path::Path;
use std::time::{Duration, Instant};

use axum::body::Body;
use axum::http::Request;
use http_body_util::BodyExt;
use ralphy_daemon::auth::AuthState;
use ralphy_daemon::desk::{self, DeskRecord, DeskStore};
use ralphy_daemon::{registry, router};
use tower::ServiceExt;

fn always_on(id: &str, kind: &str, agent: &str, repo: &str) -> DeskRecord {
    DeskRecord {
        id: id.to_owned(),
        kind: kind.to_owned(),
        agent: agent.to_owned(),
        repo: repo.to_owned(),
        always_on: true,
        ..DeskRecord::default()
    }
}

async fn sessions(app: &axum::Router) -> Vec<serde_json::Value> {
    let request = Request::get("/api/sessions?local=1")
        .body(Body::empty())
        .expect("a request");
    let reply = app.clone().oneshot(request).await.expect("a reply");
    let body = reply.into_body().collect().await.expect("a body");
    serde_json::from_slice(&body.to_bytes()).expect("a list")
}

async fn wait_for_a_session(app: &axum::Router) -> Vec<serde_json::Value> {
    let deadline = Instant::now() + Duration::from_secs(20);
    loop {
        let rows = sessions(app).await;
        if !rows.is_empty() || Instant::now() > deadline {
            return rows;
        }
        tokio::time::sleep(Duration::from_millis(50)).await;
    }
}

fn seed(dir: &Path) {
    let mut repos = registry::RegistryStore::default();
    repos.upsert("owner/r", &dir.to_string_lossy());
    registry::save_to(&repos, &dir.join("repos.toml")).expect("the registry is written");
    // The free console is first: it would start before the agent.
    let desk = DeskStore {
        windows: vec![
            always_on("shell", "console", "console", "~"),
            always_on("agent", "agent", "claude", "owner/r"),
        ],
        ..DeskStore::default()
    };
    desk::save_to(&desk, &dir.join("desk.toml")).expect("the desk is written");
}

#[tokio::test(flavor = "multi_thread")]
async fn an_always_on_agent_runs_with_no_page_and_a_free_console_does_not() {
    super::point_launcher_at_test_child();
    let dir = tempfile::tempdir().expect("a temp dir");
    seed(dir.path());
    let (_stop, shutdown) = tokio::sync::watch::channel(false);
    let app = router(
        None,
        dir.path().join("repos.toml"),
        dir.path().join("usage"),
        ralphy_daemon::StorePaths::default(),
        Instant::now(),
        shutdown,
        AuthState::localhost(),
    );
    let rows = wait_for_a_session(&app).await;
    for row in &rows {
        let close = Request::post(format!("/api/sessions/close?id={}", row["id"]))
            .body(Body::empty())
            .expect("a request");
        app.clone().oneshot(close).await.expect("a reply");
    }
    let records: Vec<&serde_json::Value> = rows.iter().map(|r| &r["record"]).collect();
    assert_eq!(records, ["agent"]);
}
