//! The readers of the peers share one request per peer and path: concurrent
//! `/api/sessions` reads, reads inside the time an answer is kept, and the
//! attention tick of a daemon that sends Telegram messages. Each fake peer is
//! an in-process router on its own port that counts the requests it gets.

use std::sync::atomic::{AtomicU64, Ordering};

use axum::routing::get as route_get;

use super::*;
use crate::attention::telegram::Notifier;
use crate::attention::tick::{tick_once, Dismissed, Runs, Seen, EVERY};
use crate::peer::join::{PeerJoin, PEER_JOIN_TTL};
use crate::peer::PeerDescriptor;

/// A fake peer: the requests it got on each route, and its descriptor.
struct FakePeer {
    sessions: Arc<AtomicU64>,
    attention: Arc<AtomicU64>,
    descriptor: PeerDescriptor,
}

/// A fake peer with the id `daemon_id`: it answers `/api/sessions` with no
/// session after `hold`, and `/api/attention` with an empty list.
async fn fake_peer(daemon_id: &str, hold: Duration) -> FakePeer {
    let sessions = Arc::new(AtomicU64::new(0));
    let attention = Arc::new(AtomicU64::new(0));
    let sessions_seen = Arc::clone(&sessions);
    let attention_seen = Arc::clone(&attention);
    let app = Router::new()
        .route(
            "/api/sessions",
            route_get(move || {
                sessions_seen.fetch_add(1, Ordering::SeqCst);
                async move {
                    tokio::time::sleep(hold).await;
                    axum::Json(serde_json::json!([]))
                }
            }),
        )
        .route(
            "/api/attention",
            route_get(move || {
                attention_seen.fetch_add(1, Ordering::SeqCst);
                async { axum::Json(serde_json::json!({ "requests": [], "present": false })) }
            }),
        );
    let listener = tokio::net::TcpListener::bind("127.0.0.1:0")
        .await
        .expect("bind a fake peer");
    let port = listener.local_addr().expect("the fake peer address").port();
    tokio::spawn(async move {
        if let Err(e) = axum::serve(listener, app).await {
            tracing::warn!(error = %e, "the fake peer stopped");
        }
    });
    FakePeer {
        sessions,
        attention,
        descriptor: PeerDescriptor {
            daemon_id: daemon_id.to_owned(),
            name: "peer".to_owned(),
            avatar: String::new(),
            address: "127.0.0.1".to_owned(),
            port,
            environment: "WSL: Ubuntu".to_owned(),
            os: String::new(),
            token: "peer-token".to_owned(),
            protocol_version: peer::PEER_PROTOCOL_VERSION,
            nudge: None,
            tunnel: None,
        },
    }
}

/// Two fake peers, announced in the store `dir`.
async fn two_peers(dir: &Path, hold: Duration) -> [FakePeer; 2] {
    let peers = [
        fake_peer("01ARZ3NDEKTSV4RRFFQ69G5FAA", hold).await,
        fake_peer("01ARZ3NDEKTSV4RRFFQ69G5FAB", hold).await,
    ];
    for peer in &peers {
        peer::write_descriptor(dir, &peer.descriptor).expect("announce the peer");
    }
    peers
}

/// The `/api/sessions` requests each of `peers` got.
fn session_requests(peers: &[FakePeer; 2]) -> [u64; 2] {
    peers
        .each_ref()
        .map(|peer| peer.sessions.load(Ordering::SeqCst))
}

/// One `/api/sessions` read on `app`, which must answer 200.
async fn read_sessions(app: Router) {
    let res = app
        .oneshot(
            Request::builder()
                .uri("/api/sessions")
                .body(Body::empty())
                .unwrap(),
        )
        .await
        .unwrap();
    assert_eq!(res.status(), StatusCode::OK);
}

/// Move the clock of the runtime on by `by`, then let it run again.
async fn advance_clock(by: Duration) {
    tokio::time::pause();
    tokio::time::advance(by).await;
    tokio::time::resume();
}

#[tokio::test]
async fn concurrent_session_reads_make_one_request_per_peer() {
    let dir = tempfile::tempdir().unwrap();
    let peers = two_peers(dir.path(), Duration::from_millis(200)).await;
    let app = desk_router(dir.path());
    futures_util::future::join_all((0..5).map(|_| read_sessions(app.clone()))).await;
    assert_eq!(session_requests(&peers), [1, 1]);
}

#[tokio::test]
async fn a_peer_join_answer_is_kept_for_one_second() {
    assert_eq!(PEER_JOIN_TTL, Duration::from_secs(1));
    let dir = tempfile::tempdir().unwrap();
    let peers = two_peers(dir.path(), Duration::ZERO).await;
    let app = desk_router(dir.path());
    read_sessions(app.clone()).await;
    assert_eq!(session_requests(&peers), [1, 1], "the first read asks");
    advance_clock(Duration::from_millis(500)).await;
    read_sessions(app.clone()).await;
    assert_eq!(session_requests(&peers), [1, 1], "a read at 0.5 s is kept");
    advance_clock(Duration::from_millis(1000)).await;
    read_sessions(app).await;
    assert_eq!(
        session_requests(&peers),
        [2, 2],
        "a read at 1.5 s asks again"
    );
}

#[tokio::test]
async fn the_notifier_asks_each_peer_four_times_a_minute() {
    let dir = tempfile::tempdir().unwrap();
    let peer = fake_peer("01ARZ3NDEKTSV4RRFFQ69G5FAC", Duration::ZERO).await;
    peer::write_descriptor(dir.path(), &peer.descriptor).expect("announce the peer");
    let config = dir.path().join("telegram.toml");
    std::fs::write(&config, "token = \"123:abc\"\nchat_id = 42\n").expect("write the config");
    let mut notifier = Notifier::new(
        config,
        Default::default(),
        Arc::new(PeerJoin::new(dir.path().join("peers"))),
        Some("01ARZ3NDEKTSV4RRFFQ69G5FAV".to_owned()),
    );
    let files = attention::done::DeskFiles {
        desk: dir.path().join("desk.toml"),
        registry: dir.path().join("repos.toml"),
    };
    let sessions = session::SessionManager::new();
    let (runs, dismissed) = (Runs::default(), Dismissed::default());
    let mut seen = Seen::default();
    let (pushes, _rx) = tokio::sync::broadcast::channel(8);
    // One tick past a minute: a read every 15 s asks at ticks 1, 6, 11, 16
    // and 21, and a read every 18 s only at ticks 1, 7, 13 and 19.
    let ticks = Duration::from_secs(60).as_secs() / EVERY.as_secs() + 1;
    for _ in 0..ticks {
        tick_once(
            &files,
            &sessions,
            (&runs, &dismissed),
            (&mut seen, &mut notifier),
            &pushes,
        )
        .await;
        advance_clock(EVERY).await;
    }
    assert_eq!(peer.attention.load(Ordering::SeqCst), 5);
}
