//! The `machine` meter of the local fleet: a main daemon joins the meter of
//! each peer in its store into the frame a page reads.

use std::path::PathBuf;
use std::time::{Duration, Instant};

use axum::extract::ws::{Message, WebSocket, WebSocketUpgrade};
use ralphy_daemon::auth::{AuthPolicy, AuthState};
use ralphy_daemon::epoch::SessionEpoch;
use ralphy_daemon::identity::Identity;
use ralphy_daemon::peer::{write_descriptor, PeerDescriptor, PEER_PROTOCOL_VERSION};
use ralphy_daemon::protocol::{self, Command, Frame};
use ralphy_daemon::{registry, router};
use serde_json::{json, Value};
use tokio::net::TcpListener;
use tokio::sync::watch;

use crate::support::{connect, next_inner, open, serve_with, Daemon, Ws};

const CHANNEL: u32 = 1;
const PEER_ID: &str = "01ARZ3NDEKTSV4RRFFQ69G5FB1";
const TOKEN: &str = "peer-token";
const WITHIN: Duration = Duration::from_secs(15);

fn descriptor(port: u16) -> PeerDescriptor {
    PeerDescriptor {
        daemon_id: PEER_ID.to_owned(),
        name: "peer".to_owned(),
        avatar: "🐙".to_owned(),
        address: "127.0.0.1".to_owned(),
        port,
        environment: "Linux: peer".to_owned(),
        os: String::new(),
        token: TOKEN.to_owned(),
        protocol_version: PEER_PROTOCOL_VERSION,
        tunnel: None,
        nudge: None,
    }
}

async fn bind() -> (TcpListener, u16) {
    let listener = TcpListener::bind("127.0.0.1:0")
        .await
        .expect("bind a local port");
    let port = listener.local_addr().expect("the bound address").port();
    (listener, port)
}

/// Wait until `stop` turns true, or its sender is gone.
async fn until_stopped(mut stop: watch::Receiver<bool>) {
    while !*stop.borrow_and_update() {
        if stop.changed().await.is_err() {
            return;
        }
    }
}

/// A peer daemon that takes the bearer `TOKEN`. `stop` ends its listener and
/// its page sockets.
struct Peer {
    port: u16,
    stop: watch::Sender<bool>,
    _store: tempfile::TempDir,
}

async fn peer() -> Peer {
    let store = tempfile::tempdir().expect("a temporary store");
    let registry_path = store.path().join("repos.toml");
    registry::save_to(&registry::RegistryStore::default(), &registry_path)
        .expect("save the registry");
    let identity = Identity {
        id: PEER_ID.parse().expect("the test id parses"),
        name: "peer".to_owned(),
        avatar: "🐙".to_owned(),
    };
    let auth = AuthState::fixed(
        AuthPolicy::Bearer(TOKEN.to_owned()),
        SessionEpoch::in_memory_detached(),
    );
    let (stop, stopped) = watch::channel(false);
    let app = router(
        Some(identity),
        registry_path,
        PathBuf::from("does-not-exist"),
        ralphy_daemon::StorePaths::default(),
        Instant::now(),
        stopped.clone(),
        auth,
    );
    let (listener, port) = bind().await;
    tokio::spawn(async move {
        axum::serve(listener, app)
            .with_graceful_shutdown(until_stopped(stopped))
            .await
            .expect("serve the peer");
    });
    Peer {
        port,
        stop,
        _store: store,
    }
}

/// A stand-in peer whose handshake passes and whose page socket refuses every open.
async fn refusing_peer() -> u16 {
    let hello = json!({ "daemon_id": PEER_ID, "protocol_version": PEER_PROTOCOL_VERSION });
    let app = axum::Router::new()
        .route(
            "/api/peer/hello",
            axum::routing::get(move || async move { axum::Json(hello) }),
        )
        .route(
            "/ws",
            axum::routing::get(
                |upgrade: WebSocketUpgrade| async move { upgrade.on_upgrade(refuse) },
            ),
        );
    let (listener, port) = bind().await;
    tokio::spawn(async move {
        axum::serve(listener, app)
            .await
            .expect("serve the stand-in peer");
    });
    port
}

/// Answer each `channel.open` on `socket` with `channel.closed` "refused".
async fn refuse(mut socket: WebSocket) {
    while let Some(Ok(message)) = socket.recv().await {
        let Message::Binary(bytes) = message else {
            continue;
        };
        let Ok(Frame::Command(open)) = protocol::decode(&bytes) else {
            continue;
        };
        if open.verb != "channel.open" {
            continue;
        }
        let closed = Command {
            id: 0,
            verb: "channel.closed".to_owned(),
            payload: json!({ "channel": open.payload.get("channel"), "reason": "refused" }),
        };
        let frame = protocol::encode(&Frame::Command(closed));
        if socket.send(Message::Binary(frame.into())).await.is_err() {
            return;
        }
    }
}

/// A main daemon whose store names the peer at `port`, and a page socket
/// with a `machine` channel opened with `fields`.
async fn main_daemon(port: u16, fields: Value) -> (Daemon, Ws) {
    let daemon = serve_with(|store| {
        write_descriptor(store, &descriptor(port)).expect("write the peer descriptor");
    })
    .await;
    let mut ws = connect(&daemon).await;
    open(&mut ws, CHANNEL, "machine", fields).await;
    (daemon, ws)
}

/// The `daemons` of the next `machine.meter` frame on `CHANNEL` within `within`.
async fn next_meter(ws: &mut Ws, within: Duration) -> Option<Vec<Value>> {
    let deadline = tokio::time::Instant::now() + within;
    loop {
        let left = deadline.saturating_duration_since(tokio::time::Instant::now());
        let inner = next_inner(ws, CHANNEL, left).await?;
        if let Ok(Frame::Command(pushed)) = protocol::decode(&inner) {
            if pushed.verb == "machine.meter" {
                return pushed.payload.get("daemons")?.as_array().cloned();
            }
        }
    }
}

/// The `daemons` of the first meter frame `done` accepts within `within`, or
/// the last frame read before the wait ended.
async fn meter_until(
    ws: &mut Ws,
    within: Duration,
    done: impl Fn(&[Value]) -> bool,
) -> Result<Vec<Value>, Vec<Value>> {
    let deadline = tokio::time::Instant::now() + within;
    let mut last = Vec::new();
    loop {
        let left = deadline.saturating_duration_since(tokio::time::Instant::now());
        let Some(daemons) = next_meter(ws, left).await else {
            return Err(last);
        };
        if done(&daemons) {
            return Ok(daemons);
        }
        last = daemons;
    }
}

/// The `state` of the entry of `daemon`, when the frame has one.
fn state_of<'a>(daemons: &'a [Value], daemon: &str) -> Option<&'a str> {
    daemons
        .iter()
        .find(|entry| entry["daemon"] == daemon)
        .and_then(|entry| entry["state"].as_str())
}

#[tokio::test]
async fn the_meter_carries_the_local_daemon_and_its_peer() {
    let peer = peer().await;
    let (_main, mut ws) = main_daemon(peer.port, json!({ "level": "meter" })).await;
    let daemons = meter_until(&mut ws, WITHIN, |d| state_of(d, PEER_ID) == Some("live"))
        .await
        .map_err(|last| format!("the peer was never live; the last frame: {last:?}"))
        .expect("this test needs the peer's entry");
    let ids: Vec<&str> = daemons
        .iter()
        .filter_map(|e| e["daemon"].as_str())
        .collect();
    assert_eq!(ids, ["local", PEER_ID], "{daemons:?}");
    for entry in &daemons {
        assert_eq!(entry["state"], "live", "{entry:?}");
        assert!(entry["at"].is_u64(), "a live entry has its time: {entry:?}");
    }
}

#[tokio::test]
async fn an_own_meter_open_answers_the_local_entry_only() {
    let peer = peer().await;
    let fields = json!({ "level": "meter", "own": true });
    let (_main, mut ws) = main_daemon(peer.port, fields).await;
    let mut frames = 0;
    let deadline = tokio::time::Instant::now() + Duration::from_secs(4);
    loop {
        let left = deadline.saturating_duration_since(tokio::time::Instant::now());
        let Some(daemons) = next_meter(&mut ws, left).await else {
            break;
        };
        frames += 1;
        let ids: Vec<&str> = daemons
            .iter()
            .filter_map(|e| e["daemon"].as_str())
            .collect();
        assert_eq!(
            ids,
            ["local"],
            "an own open names this daemon only: {daemons:?}"
        );
    }
    assert!(frames > 0, "an own open gets the local entry");
}

#[tokio::test]
async fn a_stopped_peer_turns_disconnected_with_no_numbers() {
    let peer = peer().await;
    let (_main, mut ws) = main_daemon(peer.port, json!({ "level": "meter" })).await;
    meter_until(&mut ws, WITHIN, |d| state_of(d, PEER_ID) == Some("live"))
        .await
        .map_err(|last| format!("the peer was never live; the last frame: {last:?}"))
        .expect("this test needs the peer live first");
    peer.stop.send_replace(true);
    let within = Duration::from_secs(20);
    let disconnected = |d: &[Value]| state_of(d, PEER_ID) == Some("disconnected");
    let daemons = meter_until(&mut ws, within, disconnected)
        .await
        .map_err(|last| format!("the peer never turned disconnected; the last frame: {last:?}"))
        .expect("this test needs the stopped peer's entry");
    let entry = daemons
        .iter()
        .find(|entry| entry["daemon"] == PEER_ID)
        .expect("the frame has the peer's entry");
    assert!(entry["cpu"].is_null(), "no last numbers: {entry:?}");
    assert!(entry["memory"].is_null(), "no last numbers: {entry:?}");
}

#[tokio::test]
async fn a_peer_that_refuses_machine_is_unsupported() {
    let port = refusing_peer().await;
    let (_main, mut ws) = main_daemon(port, json!({ "level": "meter" })).await;
    let daemons = meter_until(&mut ws, WITHIN, |d| state_of(d, PEER_ID).is_some())
        .await
        .map_err(|last| format!("the peer never had an entry; the last frame: {last:?}"))
        .expect("this test needs the peer's entry");
    assert_eq!(
        state_of(&daemons, PEER_ID),
        Some("unsupported"),
        "{daemons:?}"
    );
}
