//! The update job of a daemon that starts (ADR-0067, amendment of 2026-12-29, V8).

use super::*;

#[tokio::test]
async fn a_daemon_that_starts_goes_on_with_the_update_of_hosts() {
    let store = tempfile::tempdir().expect("a store");
    update_job::tests::leave_a_job(store.path());
    let app = desk_router(store.path());
    let limit = Instant::now() + Duration::from_secs(10);
    loop {
        let read = Request::get("/api/updates").body(Body::empty());
        let reply = app.clone().oneshot(read.expect("a request")).await;
        let body = body_text(reply.expect("the router answers")).await;
        let updates: serde_json::Value = serde_json::from_str(&body).expect("JSON");
        assert_eq!(updates["job"]["id"], "job");
        if updates["job"]["active"] == false {
            return;
        }
        assert!(Instant::now() < limit, "nobody goes on: {body}");
        tokio::time::sleep(Duration::from_millis(20)).await;
    }
}
