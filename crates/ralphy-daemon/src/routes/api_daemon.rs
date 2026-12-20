//! `POST /api/daemon/stop`: `ralphy daemon stop` and `restart` ask the daemon
//! to stop cleanly, so it saves every console's screen before the trees end
//! (ADR-0083 D6). Windows has no SIGTERM for a detached process.

use axum::http::StatusCode;
use axum::routing::post;
use axum::{Extension, Router};

use super::Caller;

pub(crate) fn daemon_routes() -> Router {
    Router::new().route("/api/daemon/stop", post(daemon_stop_route))
}

/// The audit layer writes the request's `action` line with who asked; this
/// says it in `daemon.log` too, then asks the server to stop.
async fn daemon_stop_route(caller: Option<Extension<Caller>>) -> StatusCode {
    let actor = caller.map(|Extension(c)| c.actor);
    tracing::info!(?actor, "a clean stop was asked");
    crate::serve::request_stop();
    StatusCode::ACCEPTED
}

#[cfg(test)]
mod tests {
    use std::path::PathBuf;
    use std::time::{Duration, Instant};

    use axum::body::Body;
    use axum::http::Request;
    use tower::ServiceExt;

    use super::*;

    #[tokio::test]
    async fn the_stop_route_asks_for_a_clean_stop() {
        let dir = tempfile::tempdir().expect("temp dir");
        let app = crate::router(
            None,
            dir.path().join("repos.toml"),
            PathBuf::from("does-not-exist"),
            crate::StorePaths::default(),
            Instant::now(),
            tokio::sync::watch::channel(false).1,
            crate::auth::AuthState::localhost(),
        );
        let req = Request::builder()
            .method("POST")
            .uri("/api/daemon/stop")
            .body(Body::empty())
            .expect("a request");
        let res = app.oneshot(req).await.expect("an answer");
        assert_eq!(res.status(), StatusCode::ACCEPTED);
        let log = std::fs::read_to_string(dir.path().join("daemon-audit.jsonl"))
            .expect("the audit log exists");
        let line: serde_json::Value = log
            .lines()
            .map(|l| serde_json::from_str(l).expect("each line is JSON"))
            .find(|l: &serde_json::Value| l["path"] == "/api/daemon/stop")
            .expect("an audit line for the stop");
        assert_eq!(line["actor"], "unknown");
        let asked = tokio::time::timeout(Duration::from_secs(5), crate::serve::shutdown_signal());
        assert!(asked.await.is_ok(), "the server was not asked to stop");
    }
}
