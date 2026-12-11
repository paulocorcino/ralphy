//! A rename through the live identity reaches the routes with no restart.

use super::*;

/// A router whose identity is `anvil`, kept in a `daemon.toml` in `dir`, and
/// the live identity it reads. The router stops when `shutdown` says so.
fn anvil_router(
    dir: &Path,
    shutdown: tokio::sync::watch::Receiver<bool>,
) -> (Router, identity::LiveIdentity, identity::Identity) {
    let path = dir.join("daemon.toml");
    let anvil = identity::baptize(&path, "anvil".into(), "🐙".into()).unwrap();
    let live = identity::LiveIdentity::new(Some(anvil.clone()), path);
    let app = router_tracking(
        live.clone(),
        dir.join("repos.toml"),
        PathBuf::from("does-not-exist"),
        StorePaths::default(),
        Instant::now(),
        shutdown,
        auth::AuthState::localhost(),
        mux::Sockets::default(),
    );
    (app, live, anvil)
}

#[tokio::test]
async fn a_rename_changes_the_identity_route_without_a_restart() {
    let dir = tempfile::tempdir().unwrap();
    let (app, live, anvil) = anvil_router(dir.path(), idle_shutdown());

    live.rename("forge".into(), "🐺".into()).unwrap();

    let shown = json_at(&app, "/api/identity").await;
    assert_eq!(shown["name"], "forge");
    assert_eq!(shown["avatar"], "🐺");
    // `/api/identity` shows no id; the handshake shows the same identity with it.
    let hello = json_at(&app, "/api/peer/hello").await;
    assert_eq!(hello["name"], "forge");
    assert_eq!(
        hello["daemon_id"],
        anvil.id.to_string(),
        "the same daemon id"
    );
}

/// The JSON body `app` answers to `GET path`, after a 200.
async fn json_at(app: &Router, path: &str) -> serde_json::Value {
    let res = app
        .clone()
        .oneshot(Request::builder().uri(path).body(Body::empty()).unwrap())
        .await
        .unwrap();
    assert_eq!(res.status(), StatusCode::OK, "{path}");
    serde_json::from_str(&body_text(res).await).unwrap()
}

#[tokio::test]
async fn a_rename_changes_the_presence_beat() {
    use futures_util::StreamExt;
    use tokio_tungstenite::tungstenite::Message as Wire;

    let dir = tempfile::tempdir().unwrap();
    // The page socket ends when the shutdown sender goes: it is held here.
    let (_running, shutdown) = tokio::sync::watch::channel(false);
    let (app, live, _anvil) = anvil_router(dir.path(), shutdown);
    let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
    let port = listener.local_addr().unwrap().port();
    tokio::spawn(async move {
        if let Err(e) = axum::serve(listener, app).await {
            panic!("the test daemon stopped: {e}");
        }
    });

    live.rename("forge".into(), "🐺".into()).unwrap();

    let (mut ws, _resp) = tokio_tungstenite::connect_async(format!("ws://127.0.0.1:{port}/ws"))
        .await
        .unwrap();
    let presence = tokio::time::timeout(Duration::from_secs(10), async {
        loop {
            match ws.next().await {
                Some(Ok(Wire::Binary(bytes))) => {
                    if let protocol::Frame::Presence(p) = protocol::decode(&bytes).unwrap() {
                        return p;
                    }
                }
                Some(Ok(_)) => {}
                other => panic!("the socket ended before a presence frame: {other:?}"),
            }
        }
    })
    .await
    .expect("a presence frame within 10 s");
    assert_eq!(presence.name.as_deref(), Some("forge"));
    assert_eq!(presence.avatar.as_deref(), Some("🐺"));
}
