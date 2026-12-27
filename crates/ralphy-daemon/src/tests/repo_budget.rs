//! `/api/repos` answers inside a time budget: a repo whose git read is late
//! comes back with its last facts, not current, and `repos.dirty` follows.

use super::*;
use crate::repo_facts::{held, REPO_FACTS_TTL};
use crate::routes::{router_with_pushes, Push, RouterDependencies};

/// Make `dir` a repo on `main`.
fn make_repo(dir: &Path) {
    std::fs::create_dir_all(dir).unwrap();
    let status = std::process::Command::new("git")
        .arg("-C")
        .arg(dir)
        .args(["init", "-q", "-b", "main"])
        .status()
        .expect("git runs (CI and the build machine have git)");
    assert!(status.success(), "git init failed in the test setup");
}

/// A registry at `<dir>/repos.toml` with the repos `owner/slow` and `owner/fast`.
fn slow_and_fast(dir: &Path) -> PathBuf {
    let registry_path = dir.join("repos.toml");
    let mut store = registry::RegistryStore::default();
    for name in ["slow", "fast"] {
        make_repo(&dir.join(name));
        // The read cost of a temp repo under load can pass the limit.
        held::fix_cost(&dir.join(name), Duration::from_millis(10));
        store.upsert(&format!("owner/{name}"), &dir.join(name).to_string_lossy());
    }
    registry::save_to(&store, &registry_path).unwrap();
    registry_path
}

async fn call(app: &Router, uri: &str) -> serde_json::Value {
    let res = app
        .clone()
        .oneshot(Request::builder().uri(uri).body(Body::empty()).unwrap())
        .await
        .unwrap();
    assert_eq!(res.status(), StatusCode::OK, "{uri}");
    serde_json::from_str(&body_text(res).await).unwrap()
}

fn row<'a>(rows: &'a serde_json::Value, id: &str) -> &'a serde_json::Value {
    rows.as_array()
        .unwrap()
        .iter()
        .find(|r| r["id"] == id)
        .unwrap_or_else(|| panic!("no row {id}: {rows}"))
}

#[tokio::test]
async fn a_slow_repo_comes_back_not_current_with_read_at() {
    let dir = tempfile::tempdir().unwrap();
    let app = fleet_router(slow_and_fast(dir.path()));
    repos_when_current(&app).await;

    tokio::time::sleep(REPO_FACTS_TTL + Duration::from_millis(200)).await;
    let release = held::hold(&dir.path().join("slow"));
    let late = tokio::time::timeout(Duration::from_secs(5), call(&app, "/api/repos"))
        .await
        .expect("/api/repos answers with one read held");

    let slow = row(&late, "owner/slow");
    assert_eq!(slow["current"], false, "{late}");
    assert_eq!(slow["head"]["name"], "main", "the last facts: {late}");
    let read_at = slow["read_at"].as_str().expect("a read_at");
    assert!(read_at.parse::<jiff::Timestamp>().is_ok(), "{read_at}");
    drop(release);
    let both: serde_json::Value = serde_json::from_str(&repos_when_current(&app).await).unwrap();
    assert_eq!(row(&both, "owner/fast")["head"]["name"], "main", "{both}");
}

#[tokio::test]
async fn a_repos_dirty_push_follows_the_slow_read() {
    let dir = tempfile::tempdir().unwrap();
    let registry_path = slow_and_fast(dir.path());
    let (_stop, shutdown) = tokio::sync::watch::channel(false);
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
        store_identity(None, &registry_path),
        registry_path,
        (PathBuf::from("does-not-exist"), StorePaths::default()),
        (Instant::now(), attention::tick::EVERY),
        (shutdown, dependencies),
    );
    let mut heard = pushes.subscribe();
    let release = held::hold(&dir.path().join("slow"));
    let late = call(&app, "/api/repos").await;
    assert_eq!(row(&late, "owner/slow")["current"], false, "{late}");
    // A cold read of the fast repo under load can be late too, with its own push.
    let late_rows = late
        .as_array()
        .unwrap()
        .iter()
        .filter(|r| r["current"] == false)
        .count();
    release.send(()).unwrap();

    let mut repos_dirty = 0;
    let quiet_after = tokio::time::Instant::now() + Duration::from_secs(3);
    while let Ok(push) = tokio::time::timeout_at(quiet_after, heard.recv()).await {
        if push.unwrap() == Push::Repos {
            repos_dirty += 1;
        }
    }
    assert_eq!(repos_dirty, late_rows, "one repos.dirty for each late read");
}

#[tokio::test]
async fn one_slow_repo_keeps_its_peer_answered_in_the_fleet() {
    let peer_dir = tempfile::tempdir().unwrap();
    let peer_app = fleet_router(slow_and_fast(peer_dir.path()));
    let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
    let port = listener.local_addr().unwrap().port();
    let serving = tokio::spawn(async move {
        // The peer serves until the test aborts its task.
        match axum::serve(listener, peer_app).await {
            Ok(()) | Err(_) => {}
        }
    });

    let dir = tempfile::tempdir().unwrap();
    let registry_path = dir.path().join("repos.toml");
    registry::save_to(&registry::RegistryStore::default(), &registry_path).unwrap();
    peer::write_descriptor(
        dir.path(),
        &peer::PeerDescriptor {
            daemon_id: ulid::Ulid::nil().to_string(),
            name: "anvil".into(),
            avatar: "🐙".into(),
            address: "127.0.0.1".into(),
            port,
            environment: "WSL: Ubuntu-22.04".into(),
            os: String::new(),
            token: "tok".into(),
            protocol_version: peer::PEER_PROTOCOL_VERSION,
            tunnel: None,
            nudge: None,
        },
    )
    .unwrap();
    let app = desk_router(dir.path());

    let release = held::hold(&peer_dir.path().join("slow"));
    let fleet = tokio::time::timeout(Duration::from_secs(8), call(&app, "/api/fleet"))
        .await
        .expect("/api/fleet answers while the peer holds a read");
    assert_eq!(fleet["peers"][0]["state"], "reachable", "{fleet}");
    let slow = row(&fleet["repos"], "owner/slow");
    assert_eq!(slow["peer_state"], "reachable", "{fleet}");
    drop(release);
    serving.abort();
}

#[test]
fn an_old_peer_repo_row_without_the_new_fields_still_parses() {
    let today = br#"[{"id":"owner/r","path":"/home/p/r","reachable":true,"branch":"main"}]"#;
    let store = fleet::store_from_repos_json(today).expect("today's row parses");
    let row = store.get("owner/r").expect("the row");
    assert!(row.current, "an old row is current");
    assert_eq!(row.read_at, None);

    let late = br#"[{"id":"owner/r","path":"/p","reachable":true,
        "current":false,"read_at":"2026-12-11T10:00:00Z"}]"#;
    let store = fleet::store_from_repos_json(late).expect("the new row parses");
    let row = store.get("owner/r").expect("the row");
    assert!(!row.current, "a late row is not current");
    assert_eq!(row.read_at.as_deref(), Some("2026-12-11T10:00:00Z"));
}
