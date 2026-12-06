use std::path::PathBuf;
use std::sync::Arc;

use axum::body::Body;
use axum::http::{header, Request, StatusCode};
use tower::ServiceExt;

use crate::{auth, epoch, router, totp, StorePaths};

fn session_router(token: &str) -> axum::Router {
    let session_epoch = epoch::SessionEpoch::in_memory_detached();
    let policy = auth::AuthPolicy::Session(Arc::new(auth::SessionAuth {
        token: token.to_owned(),
        totp: totp::Seed::from_bytes(b"12345678901234567890".to_vec()),
        password: None,
        epoch: session_epoch.clone(),
        revoked: auth::RevokedLogins::default(),
    }));
    let (_tx, shutdown) = tokio::sync::watch::channel(false);
    router(
        None,
        PathBuf::from("does-not-exist"),
        PathBuf::from("does-not-exist"),
        StorePaths::default(),
        std::time::Instant::now(),
        shutdown,
        auth::AuthState::fixed(policy, session_epoch),
    )
}

fn get(bearer: Option<&str>) -> Request<Body> {
    let mut req = Request::builder().uri("/api/shell-env");
    if let Some(token) = bearer {
        req = req.header(header::AUTHORIZATION, format!("Bearer {token}"));
    }
    req.body(Body::empty()).expect("a request")
}

#[tokio::test]
async fn api_shell_env_serves_names_only() {
    let app = session_router("tok");
    let refused = app.clone().oneshot(get(None)).await.expect("answers");
    assert_eq!(refused.status(), StatusCode::UNAUTHORIZED);

    let response = app.oneshot(get(Some("tok"))).await.expect("answers");
    assert_eq!(response.status(), StatusCode::OK);
    let body = axum::body::to_bytes(response.into_body(), 1 << 16)
        .await
        .expect("the body");
    let json: serde_json::Value = serde_json::from_slice(&body).expect("JSON");
    let object = json.as_object().expect("an object");
    let mut keys: Vec<&str> = object.keys().map(String::as_str).collect();
    keys.sort_unstable();
    assert_eq!(keys, ["names", "reason", "state"]);
    assert_eq!(json["state"], "not_used", "a test daemon does not start it");
    assert!(json["names"].is_array());
}

#[test]
fn a_resolved_reply_has_the_names_and_no_value() {
    let status = crate::shell_env::ShellEnvStatus {
        state: crate::shell_env::ShellEnvState::Resolved,
        reason: None,
        names: vec!["RALPHY_A".into(), "RALPHY_B".into()],
    };
    let json = serde_json::to_value(super::reply(status)).expect("JSON");
    assert_eq!(
        json,
        serde_json::json!({"state": "resolved", "reason": null, "names": ["RALPHY_A", "RALPHY_B"]})
    );
}
