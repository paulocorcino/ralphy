//! The end of the first-run setup is pushed to every open page.

use super::*;
use crate::routes::{router_with_pushes, Push, RouterDependencies};

use crate::tests::golden;

/// A router over a store with a pending setup, and its push bus.
fn pending_router(
    dir: &Path,
) -> (
    Router,
    tokio::sync::broadcast::Receiver<Push>,
    tokio::sync::watch::Sender<bool>,
) {
    setup::first_start(dir, "build-box").unwrap();
    let identity = identity::load_from(&dir.join("daemon.toml")).unwrap();
    let (stop, shutdown) = tokio::sync::watch::channel(false);
    let dependencies = RouterDependencies {
        auth: auth::AuthState::localhost(),
        roster_locator: Arc::new(session::Agent::locate_program),
        page_sockets: mux::Sockets::default(),
        neighbor_ports: None,
        quota_tick: false,
        engines: ralphy_containers::EngineSearch::default(),
        operations: mux::Sockets::default(),
        cloud_storage: None,
    };
    let (app, pushes) = router_with_pushes(
        store_identity(identity, &dir.join("repos.toml")),
        dir.join("repos.toml"),
        (PathBuf::from("does-not-exist"), StorePaths::default()),
        (Instant::now(), attention::tick::EVERY),
        (shutdown, dependencies),
    );
    (app, pushes.subscribe(), stop)
}

async fn post(app: &Router, path: &str, cookie: Option<&str>, body: String) -> Response {
    let mut req = Request::builder()
        .method("POST")
        .uri(path)
        .header(header::CONTENT_TYPE, "application/x-www-form-urlencoded");
    if let Some(cookie) = cookie {
        req = req.header(header::COOKIE, cookie);
    }
    app.clone()
        .oneshot(req.body(Body::from(body)).unwrap())
        .await
        .unwrap()
}

#[tokio::test]
async fn the_end_of_the_setup_pushes_setup_dirty() {
    let finished = tempfile::tempdir().unwrap();
    let (app, mut pushes, _stop) = pending_router(finished.path());
    let code = std::fs::read_to_string(finished.path().join("setup-code")).unwrap();
    let traded = post(
        &app,
        "/api/setup/code",
        None,
        format!("code={}", code.trim()),
    )
    .await;
    assert_eq!(traded.status(), StatusCode::OK);
    assert!(pushes.try_recv().is_err(), "the trade pushes nothing");
    let cookie = traded
        .headers()
        .get(header::SET_COOKIE)
        .and_then(|v| v.to_str().ok())
        .and_then(|v| v.split(';').next())
        .unwrap()
        .to_owned();
    let ended = post(&app, "/api/setup/finish", Some(&cookie), String::new()).await;
    assert_eq!(ended.status(), StatusCode::OK);
    let heard = pushes.try_recv().unwrap();
    assert_eq!(heard, Push::Setup);
    assert_eq!(heard.verb(), "setup.dirty");
    golden::check(heard.verb(), heard.payload(), &[]);
    assert!(pushes.try_recv().is_err(), "one push for one end");

    let dismissed = tempfile::tempdir().unwrap();
    let (app, mut pushes, _stop) = pending_router(dismissed.path());
    let closed = post(&app, "/api/setup/dismiss", None, String::new()).await;
    assert_eq!(closed.status(), StatusCode::OK);
    assert_eq!(pushes.try_recv().unwrap(), Push::Setup);
    let again = post(&app, "/api/setup/dismiss", None, String::new()).await;
    assert_eq!(again.status(), StatusCode::CONFLICT);
    assert!(
        pushes.try_recv().is_err(),
        "a refused dismiss pushes nothing"
    );
}
