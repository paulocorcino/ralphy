//! The cloud claim on a peer: one main daemon holds it at a time, a peer with its own
//! connection refuses it, only a daemon's bearer takes it, and only its holder gets the vault
//! bytes.

use std::sync::Arc;

use axum::http::{header, StatusCode};

use super::tests::{
    answer, claim, page_cookie, peer_router, peer_router_with, registered_vault, request,
    session_policy, vault_uri_for, DAEMON, MAIN_A,
};
use crate::auth;

const MAIN_B: &str = "01ARZ3NDEKTSV4RRFFQ69G5FAB";

#[tokio::test]
async fn the_peer_takes_one_cloud_claim_at_a_time() {
    let dir = tempfile::tempdir().expect("a temp dir");
    let app = peer_router(dir.path(), auth::AuthState::localhost());
    let (status, body) = claim(&app, MAIN_A).await;
    assert_eq!(status, StatusCode::OK, "{body}");
    assert_eq!(body["held_by"], MAIN_A, "{body}");
    let (status, body) = claim(&app, MAIN_B).await;
    assert_eq!(status, StatusCode::CONFLICT, "{body}");
    assert_eq!(body["held_by"], MAIN_A, "{body}");
    let (status, body) = claim(&app, MAIN_A).await;
    assert_eq!(status, StatusCode::OK, "the renewal: {body}");
    assert_eq!(body["held_by"], MAIN_A, "{body}");
}

#[tokio::test]
async fn a_peer_with_its_own_connection_refuses_the_cloud_claim() {
    let dir = tempfile::tempdir().expect("a temp dir");
    let storage = Arc::new(ralphy_cloud_storage::InMemory::new());
    ralphy_cloud_storage::CloudStorage::connect(storage.as_ref()).expect("connect");
    let app = peer_router_with(dir.path(), auth::AuthState::localhost(), Some(storage));
    let (status, body) = claim(&app, MAIN_A).await;
    assert_eq!(status, StatusCode::CONFLICT, "{body}");
    assert_eq!(body, serde_json::json!({ "reason": "own-connection" }));
}

#[tokio::test]
async fn a_cloud_claim_with_a_bad_id_is_refused() {
    let dir = tempfile::tempdir().expect("a temp dir");
    let app = peer_router(dir.path(), auth::AuthState::localhost());
    let own = ulid::Ulid::nil().to_string();
    for bad in ["", own.as_str()] {
        let (status, body) = claim(&app, bad).await;
        assert_eq!(status, StatusCode::BAD_REQUEST, "{bad:?}: {body}");
    }
    assert_eq!(claim(&app, MAIN_A).await.0, StatusCode::OK, "a good id");
}

#[tokio::test]
async fn a_page_cannot_claim_a_peer_for_cloud_sends() {
    let dir = tempfile::tempdir().expect("a temp dir");
    let (policy, session_epoch) = session_policy();
    let app = peer_router(dir.path(), auth::AuthState::fixed(policy, session_epoch));
    let cookie = page_cookie(&app).await;
    let body = serde_json::json!({ "daemon_id": MAIN_A }).to_string();
    let page = request(
        "POST",
        "/api/cloud-storage/main",
        &body,
        &[(header::COOKIE, &cookie)],
    );
    let (status, _) = answer(&app, page).await;
    assert_eq!(status, StatusCode::FORBIDDEN);
}

#[tokio::test]
async fn the_vault_bytes_go_only_to_the_holder_of_the_claim() {
    let dir = tempfile::tempdir().expect("a temp dir");
    registered_vault(dir.path());
    crate::vault::set_vault_space(dir.path(), true).expect("the switch is on");
    let app = peer_router(dir.path(), auth::AuthState::localhost());
    assert_eq!(claim(&app, MAIN_A).await.0, StatusCode::OK);
    let asked_by_b = request("GET", &vault_uri_for(MAIN_B), "", &[DAEMON]);
    let (status, body) = answer(&app, asked_by_b).await;
    assert_eq!(status, StatusCode::CONFLICT, "{body}");
    assert_eq!(body, serde_json::Value::Null, "no bytes: {body}");
    let asked_by_a = request("GET", &vault_uri_for(MAIN_A), "", &[DAEMON]);
    let (status, body) = answer(&app, asked_by_a).await;
    assert_eq!(status, StatusCode::OK, "{body}");
    assert!(body["bytes"].is_string(), "{body}");
}

#[tokio::test]
async fn the_vault_list_names_the_holder_of_the_claim() {
    let dir = tempfile::tempdir().expect("a temp dir");
    registered_vault(dir.path());
    let app = peer_router(dir.path(), auth::AuthState::localhost());
    let uri = "/api/cloud-storage/main/vaults";
    let (_, before) = answer(&app, request("GET", uri, "", &[DAEMON])).await;
    assert_eq!(before["main"], serde_json::Value::Null, "{before}");
    assert_eq!(claim(&app, MAIN_A).await.0, StatusCode::OK);
    let (status, list) = answer(&app, request("GET", uri, "", &[DAEMON])).await;
    assert_eq!(status, StatusCode::OK, "{list}");
    assert_eq!(list["main"], MAIN_A, "{list}");
}
