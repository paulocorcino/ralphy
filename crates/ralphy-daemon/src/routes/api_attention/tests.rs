use std::collections::{BTreeSet, HashSet};
use std::path::PathBuf;
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

use axum::body::Body;
use axum::http::Request;
use tower::ServiceExt;

use super::{idle_look, DISMISS_MAX_BYTES};
use crate::attention::dismissals::Dismissals;
use crate::attention::tick::Runs;
use crate::desk::{DeskRecord, DeskStore};
use crate::session::{console_spec, SessionManager};
use crate::{auth, router, StorePaths};

/// The status of `POST /api/attention/dismiss` with `body`, on a router with
/// no peers and no console.
async fn dismiss_status(body: String) -> u16 {
    let dir = tempfile::tempdir().expect("a temp dir");
    let (_tx, shutdown) = tokio::sync::watch::channel(false);
    let response = router(
        None,
        dir.path().join("repos.toml"),
        PathBuf::from("does-not-exist"),
        StorePaths::default(),
        Instant::now(),
        shutdown,
        auth::AuthState::localhost(),
    )
    .oneshot(
        Request::builder()
            .method("POST")
            .uri("/api/attention/dismiss")
            .header("content-type", "application/json")
            .body(Body::from(body))
            .expect("a request"),
    )
    .await
    .expect("the router answers");
    response.status().as_u16()
}

#[tokio::test]
async fn a_dismiss_body_over_the_cap_is_refused() {
    let id = |len: usize| format!(r#"{{"id":"{}"}}"#, "x".repeat(len));
    let fits = DISMISS_MAX_BYTES - id(0).len();
    assert_eq!(
        dismiss_status(id(fits)).await,
        404,
        "a body at the cap is read: an id that names no request"
    );
    assert_eq!(dismiss_status(id(fits + 1)).await, 413);
}

#[tokio::test]
async fn dismissing_a_machine_request_is_refused() {
    let nearly_full = ralphy_machine::Volumes {
        volumes: vec![ralphy_machine::Volume {
            mount: "/no-such-disk".to_owned(),
            total: 100_000_000_000,
            free: 1_000_000_000,
            disks: Vec::new(),
        }],
        unreadable: Vec::new(),
    };
    crate::machine::WARNINGS.disks(0, &nearly_full);
    let body = r#"{"id":"machine-disk:%2Fno-such-disk"}"#.to_owned();
    assert_eq!(dismiss_status(body).await, 409);
}

/// What the idle-time trigger reads: the Always on records of the desk and
/// the consoles with an open request.
#[tokio::test(flavor = "multi_thread")]
async fn the_idle_look_reads_the_desk_and_the_open_requests() {
    let dir = tempfile::tempdir().expect("a temp dir");
    let sessions = Arc::new(SessionManager::new());
    let files = crate::agent_state::StatusFiles::for_session(dir.path(), 1);
    let status = files.status.clone();
    let mut spec = console_spec(std::env::temp_dir(), 24, 80, None);
    spec.status = Some(files);
    let (repo, agent, kind) = ("owner/r".into(), "claude".into(), "agent".into());
    let (id, _attachment) = sessions
        .spawn_attached(repo, agent, kind, None, None, None, spec)
        .expect("the platform shell must spawn");
    let desk = dir.path().join("desk.toml");
    let record = |id: &str, always_on| DeskRecord {
        id: id.to_owned(),
        always_on,
        ..DeskRecord::default()
    };
    let store = DeskStore {
        windows: vec![record("w-1", true), record("w-2", false)],
        ..DeskStore::default()
    };
    crate::desk::save_to(&store, &desk).expect("a desk");
    let dismissed = Dismissals::in_store_of(&dir.path().join("repos.toml"));
    let look = idle_look(
        Arc::clone(&sessions),
        desk.clone(),
        (Runs::default(), Arc::new(Mutex::new(dismissed))),
    );
    let quiet = look().await.expect("the desk is read");
    assert!(quiet.open_requests.is_empty());

    let waits = r#"{"event":"PermissionRequest","session_id":"s1","tool_name":"Bash","ts":"t"}"#;
    std::fs::write(&status, format!("{waits}\n")).expect("the hook line");
    let deadline = Instant::now() + Duration::from_secs(30);
    loop {
        let seen = look().await.expect("the desk is read");
        assert_eq!(seen.always_on, BTreeSet::from(["w-1".to_owned()]));
        if seen.open_requests == HashSet::from([id]) {
            break;
        }
        assert!(Instant::now() < deadline, "the request never opened");
        tokio::time::sleep(Duration::from_millis(20)).await;
    }

    std::fs::write(&desk, "not toml").expect("a broken desk");
    assert!(
        look().await.is_none(),
        "a desk that is not read ends nothing"
    );
}
