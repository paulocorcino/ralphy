//! The peer command route and its body cap.

use super::*;

/// POST `body` to `/api/peer/command` on a daemon with one registered repo,
/// `owner/cap`; return the status.
async fn peer_command_status(body: Vec<u8>) -> StatusCode {
    let dir = tempfile::tempdir().unwrap();
    let registry_path = dir.path().join("repos.toml");
    let mut store = registry::RegistryStore::default();
    store.upsert("owner/cap", &dir.path().to_string_lossy());
    registry::save_to(&store, &registry_path).unwrap();
    let resp = fleet_router(registry_path)
        .oneshot(
            Request::builder()
                .method("POST")
                .uri("/api/peer/command")
                .header(header::CONTENT_TYPE, "application/json")
                .body(Body::from(body))
                .unwrap(),
        )
        .await
        .unwrap();
    resp.status()
}

/// A paste forwarded to a peer carries a whole image: a 4 MiB `image.write`
/// is under the transport cap, so the peer route takes it.
#[tokio::test]
async fn peer_command_takes_a_4_mib_image() {
    let mut png = b"\x89PNG\r\n\x1a\n\x00\x00\x00\rIHDR".to_vec();
    png.resize(
        usize::try_from(tree::MAX_IMAGE_BYTES).expect("4 MiB fits usize"),
        0,
    );
    let body = serde_json::json!({
        "id": 1,
        "verb": "image.write",
        "payload": {"repo": "owner/cap", "base64": data_encoding::BASE64.encode(&png)},
    });
    let status = peer_command_status(body.to_string().into_bytes()).await;
    assert_ne!(status, StatusCode::PAYLOAD_TOO_LARGE);
    assert_eq!(status, StatusCode::OK);
}

/// A body over the transport cap is refused before it is parsed.
#[tokio::test]
async fn peer_command_refuses_a_body_over_the_cap() {
    let body = vec![b' '; tree::MAX_COMMAND_BYTES + 1];
    assert_eq!(
        peer_command_status(body).await,
        StatusCode::PAYLOAD_TOO_LARGE
    );
}

/// A peer daemon is refused every vault verb before anything runs: it never reads or writes
/// the vault of this daemon.
#[tokio::test]
async fn peer_command_refuses_every_vault_verb() {
    let dir = tempfile::tempdir().expect("a temp store");
    let checkout = dir.path().join("checkout");
    std::fs::create_dir(&checkout).expect("the checkout folder");
    let registry_path = dir.path().join("repos.toml");
    let mut store = registry::RegistryStore::default();
    store.upsert("owner/vault", &checkout.to_string_lossy());
    registry::save_to(&store, &registry_path).expect("the registry");
    let password = "correct-horse-vault-peer-route";
    std::fs::write(checkout.join("app.env"), "A=1").expect("the file");
    for verb in vault_access::every_vault_verb() {
        let payload = serde_json::json!({
            "repo": "owner/vault", "password": password, "confirm": password, "path": "app.env",
        });
        let body = serde_json::json!({ "id": 1, "verb": verb, "payload": payload });
        let resp = fleet_router(registry_path.clone())
            .oneshot(
                Request::builder()
                    .method("POST")
                    .uri("/api/peer/command")
                    .header(header::CONTENT_TYPE, "application/json")
                    .body(Body::from(body.to_string()))
                    .expect("the request builds"),
            )
            .await
            .expect("the route answers");
        assert_eq!(resp.status(), StatusCode::OK);
        let reply: serde_json::Value =
            serde_json::from_str(&body_text(resp).await).expect("the reply is JSON");
        assert_eq!(reply["status"], "error", "{verb}: {reply}");
        assert_eq!(
            reply["failure"]["code"], "vault-on-a-peer",
            "{verb}: {reply}"
        );
    }
    assert!(!checkout.join(".ralphy.vault").exists());
    assert!(!checkout.join(".gitattributes").exists());
    assert!(!checkout.join(".gitignore").exists());
    assert!(!dir.path().join("vaults").exists());
}
