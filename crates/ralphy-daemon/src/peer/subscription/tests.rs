//! The shared peer subscription against a real peer daemon on a loopback
//! port, stand-in peers that refuse every open or fall silent, and a port
//! with no listener.

use std::path::PathBuf;
use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::Arc;
use std::time::{Duration, Instant};

use axum::extract::ws::{Message, WebSocket, WebSocketUpgrade};
use axum::routing::get;
use serde_json::json;
use tokio::net::TcpListener;

use super::*;
use crate::peer::PEER_PROTOCOL_VERSION;
use crate::protocol::{self, Command, Frame};

const LOCAL_ID: &str = "01ARZ3NDEKTSV4RRFFQ69G5FB0";
const PEER_ID: &str = "01ARZ3NDEKTSV4RRFFQ69G5FB1";
const TOKEN: &str = "peer-token";
const WITHIN: Duration = Duration::from_secs(15);
const QUICK: Timing = Timing {
    linger: Duration::from_millis(200),
    retry: Duration::from_millis(300),
    refused: Duration::from_millis(600),
    silence: Duration::from_secs(10),
};

fn subscriptions() -> Arc<PeerSubscriptions> {
    let me = SelfRef {
        port: 1,
        daemon_id: LOCAL_ID,
    };
    PeerSubscriptions::new(me, QUICK)
}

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

/// The meter open a main daemon sends.
fn meter() -> Value {
    json!({ "level": "meter", "own": true })
}

async fn bind() -> (TcpListener, u16) {
    let listener = TcpListener::bind("127.0.0.1:0")
        .await
        .expect("bind a local port");
    let port = listener.local_addr().expect("the bound address").port();
    (listener, port)
}

/// A peer daemon that takes the bearer `TOKEN`, served until it drops.
struct Peer {
    port: u16,
    _shutdown: watch::Sender<bool>,
    _store: tempfile::TempDir,
}

fn serve_peer(listener: TcpListener) -> Peer {
    let port = listener.local_addr().expect("the bound address").port();
    let store = tempfile::tempdir().expect("a temporary store");
    let registry_path = store.path().join("repos.toml");
    crate::registry::save_to(&crate::registry::RegistryStore::default(), &registry_path)
        .expect("save the registry");
    let identity = crate::identity::Identity {
        id: PEER_ID.parse().expect("the test id parses"),
        name: "peer".to_owned(),
        avatar: "🐙".to_owned(),
    };
    let auth = crate::auth::AuthState::fixed(
        crate::auth::AuthPolicy::Bearer(TOKEN.to_owned()),
        crate::epoch::SessionEpoch::in_memory_detached(),
    );
    let (shutdown, rx) = watch::channel(false);
    let app = crate::router(
        Some(identity),
        registry_path,
        PathBuf::from("does-not-exist"),
        crate::StorePaths::default(),
        Instant::now(),
        rx,
        auth,
    );
    tokio::spawn(async move { axum::serve(listener, app).await });
    Peer {
        port,
        _shutdown: shutdown,
        _store: store,
    }
}

async fn peer() -> Peer {
    serve_peer(bind().await.0)
}

/// What a stand-in peer answers to each `channel.open`.
#[derive(Debug, Clone, Copy)]
enum StandIn {
    /// `channel.closed` "refused".
    Refuses,
    /// One frame on the channel, then nothing while the socket stays open.
    FallsSilent,
    /// `Refuses` a `detail` open and answers any other as `FallsSilent`, as
    /// a peer that knows only the `meter` level.
    RefusesDetail,
    /// `Refuses` two opens, then answers as `FallsSilent`, as a peer that was
    /// updated.
    RefusesTwice,
}

/// A stand-in peer whose handshake passes and whose page socket answers
/// every open as `stand_in` says; it counts the opens it took.
async fn stand_in_peer(stand_in: StandIn) -> (Arc<AtomicUsize>, u16) {
    let opens = Arc::new(AtomicUsize::new(0));
    let counted = Arc::clone(&opens);
    let hello = json!({ "daemon_id": PEER_ID, "protocol_version": PEER_PROTOCOL_VERSION });
    let app = axum::Router::new()
        .route(
            "/api/peer/hello",
            get(move || async move { axum::Json(hello) }),
        )
        .route(
            "/ws",
            get(move |upgrade: WebSocketUpgrade| {
                let opens = Arc::clone(&counted);
                async move { upgrade.on_upgrade(move |socket| answer(socket, opens, stand_in)) }
            }),
        );
    let (listener, port) = bind().await;
    tokio::spawn(async move { axum::serve(listener, app).await });
    (opens, port)
}

/// Answer each `channel.open` on `socket` as `stand_in` says.
async fn answer(mut socket: WebSocket, opens: Arc<AtomicUsize>, stand_in: StandIn) {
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
        let before = opens.fetch_add(1, Ordering::SeqCst);
        let not_yet_updated = matches!(stand_in, StandIn::RefusesTwice) && before < 2;
        let now = if not_yet_updated {
            StandIn::Refuses
        } else {
            stand_in
        };
        for frame in reply(now, &open) {
            if socket.send(Message::Binary(frame.into())).await.is_err() {
                return;
            }
        }
    }
}

/// The socket messages that answer `open`.
fn reply(stand_in: StandIn, open: &Command) -> Vec<Vec<u8>> {
    let channel = &open.payload["channel"];
    let refuses_detail = open.payload["level"] == "detail";
    match stand_in {
        StandIn::RefusesDetail if refuses_detail => reply(StandIn::Refuses, open),
        StandIn::RefusesDetail => reply(StandIn::FallsSilent, open),
        StandIn::Refuses => {
            let closed = Command {
                id: 0,
                verb: "channel.closed".to_owned(),
                payload: json!({ "channel": channel, "reason": "refused" }),
            };
            vec![protocol::encode(&Frame::Command(closed))]
        }
        StandIn::FallsSilent | StandIn::RefusesTwice => {
            let meter = Command {
                id: 0,
                verb: "machine.meter".to_owned(),
                payload: json!({ "daemons": [] }),
            };
            let inner = protocol::encode(&Frame::Command(meter));
            let id = channel.as_u64().and_then(|id| u32::try_from(id).ok());
            protocol::cut(id.expect("the open names its channel"), &inner)
                .iter()
                .map(protocol::encode)
                .collect()
        }
    }
}

/// Whether `holds` becomes true within the wait.
async fn becomes(holds: impl Fn() -> bool) -> bool {
    let deadline = Instant::now() + WITHIN;
    while Instant::now() < deadline {
        if holds() {
            return true;
        }
        tokio::time::sleep(Duration::from_millis(20)).await;
    }
    holds()
}

fn is(hold: &SubscriptionHold, want: &PeerState) -> bool {
    hold.state().borrow().as_ref() == Some(want)
}

#[tokio::test]
async fn two_holds_of_one_peer_share_one_upstream() {
    let peer = peer().await;
    let subscriptions = subscriptions();
    let d = descriptor(peer.port);
    let _first = subscriptions.hold(&d, SharedKind::Machine, meter());
    let _second = subscriptions.hold(&d, SharedKind::Machine, meter());
    assert!(
        becomes(|| subscriptions.upstreams() >= 1).await,
        "the peer is subscribed"
    );
    tokio::time::sleep(Duration::from_millis(500)).await;
    assert_eq!(subscriptions.upstreams(), 1, "one upstream for two holds");
}

#[tokio::test]
async fn a_hold_goes_on_with_the_new_token_of_its_peer() {
    let peer = peer().await;
    let mut stored = descriptor(peer.port);
    let store = tempfile::tempdir().expect("a temporary store");
    crate::peer::write_descriptor(store.path(), &stored).expect("the descriptor is saved");
    renew::start(store.path().to_owned());
    stored.token = "the-old-token".to_owned();
    let subscriptions = subscriptions();
    let _hold = subscriptions.hold(&stored, SharedKind::Machine, meter());
    assert!(
        becomes(|| subscriptions.upstreams() == 1).await,
        "the hold reads the token from the store before it dials"
    );
}

#[test]
fn the_machine_union_merges_the_views() {
    let holds = [
        json!({ "level": "meter", "own": true, "views": ["b"] }),
        json!({ "level": "meter", "own": true, "views": ["a", "b"] }),
    ];
    assert_eq!(
        SharedKind::Machine.union(&holds),
        json!({ "level": "meter", "own": true, "views": ["a", "b"] })
    );
}

#[tokio::test]
async fn the_upstream_ends_after_the_linger() {
    let peer = peer().await;
    let subscriptions = subscriptions();
    let hold = subscriptions.hold(&descriptor(peer.port), SharedKind::Machine, meter());
    assert!(
        becomes(|| subscriptions.upstreams() == 1).await,
        "the peer is subscribed"
    );
    drop(hold);
    tokio::time::sleep(Duration::from_millis(100)).await;
    assert_eq!(
        subscriptions.upstreams(),
        1,
        "the upstream still runs 100 ms after the last hold"
    );
    tokio::time::sleep(Duration::from_millis(300)).await;
    assert_eq!(
        subscriptions.upstreams(),
        0,
        "the upstream is gone 400 ms after the last hold"
    );
}

/// The first round is two opens: the detail, then the meter alone.
#[tokio::test]
async fn a_peer_that_refused_is_asked_again_for_everything_later() {
    let (_opens, port) = stand_in_peer(StandIn::RefusesTwice).await;
    let subscriptions = subscriptions();
    let detail = json!({ "level": "detail", "views": ["performance"] });
    let start = Instant::now();
    let hold = subscriptions.hold(&descriptor(port), SharedKind::Machine, detail);
    assert!(
        becomes(|| is(&hold, &PeerState::Unsupported)).await,
        "the peer reads as unsupported: {:?}",
        hold.state().borrow()
    );
    assert!(
        becomes(|| matches!(*hold.state().borrow(), Some(PeerState::Live(_)))).await,
        "the updated peer is live with the same hold: {:?}",
        hold.state().borrow()
    );
    assert!(start.elapsed() >= QUICK.refused, "not again and again");
}

#[tokio::test]
async fn a_peer_that_refuses_detail_keeps_its_meter() {
    let (opens, port) = stand_in_peer(StandIn::RefusesDetail).await;
    let subscriptions = subscriptions();
    let d = descriptor(port);
    let meter_hold = subscriptions.hold(&d, SharedKind::Machine, meter());
    let detail = json!({ "level": "detail", "views": ["performance"] });
    let _detail_hold = subscriptions.hold(&d, SharedKind::Machine, detail);
    let meter_only = || matches!(*meter_hold.state().borrow(), Some(PeerState::MeterOnly(_)));
    assert!(
        becomes(meter_only).await,
        "the meter goes on at the meter level: {:?}",
        meter_hold.state().borrow()
    );
    tokio::time::sleep(QUICK.retry * 4).await;
    assert!(meter_only(), "{:?}", meter_hold.state().borrow());
    assert!(opens.load(Ordering::SeqCst) <= 3, "no open again and again");
}

#[tokio::test]
async fn an_unreachable_peer_is_disconnected_and_dialed_again() {
    let (listener, port) = bind().await;
    drop(listener);
    let subscriptions = subscriptions();
    let hold = subscriptions.hold(&descriptor(port), SharedKind::Machine, meter());
    assert!(
        becomes(|| is(&hold, &PeerState::Disconnected)).await,
        "a peer with no listener reads as disconnected: {:?}",
        hold.state().borrow()
    );
    let listener = TcpListener::bind(("127.0.0.1", port))
        .await
        .expect("the port of the peer is free again");
    let _peer = serve_peer(listener);
    assert!(
        becomes(|| subscriptions.upstreams() == 1).await,
        "the peer is dialed again once it listens"
    );
}

/// The peer's heartbeat comes every 2 s and its meter frames every 5 s, so a
/// 3 s limit holds only when a heartbeat restarts it.
#[tokio::test]
async fn a_peer_that_only_beats_between_frames_stays_live() {
    let peer = peer().await;
    let me = SelfRef {
        port: 1,
        daemon_id: LOCAL_ID,
    };
    let silence = Duration::from_secs(3);
    let subscriptions = PeerSubscriptions::new(me, Timing { silence, ..QUICK });
    let hold = subscriptions.hold(&descriptor(peer.port), SharedKind::Machine, meter());
    let live = || matches!(*hold.state().borrow(), Some(PeerState::Live(_)));
    assert!(
        becomes(live).await,
        "the peer is live: {:?}",
        hold.state().borrow()
    );
    let until = Instant::now() + Duration::from_secs(8);
    while Instant::now() < until {
        assert!(
            live(),
            "a beating peer stays live: {:?}",
            hold.state().borrow()
        );
        tokio::time::sleep(Duration::from_millis(100)).await;
    }
}

#[tokio::test]
async fn a_silent_peer_is_disconnected_and_dialed_again() {
    let (opens, port) = stand_in_peer(StandIn::FallsSilent).await;
    let me = SelfRef {
        port: 1,
        daemon_id: LOCAL_ID,
    };
    let silence = Duration::from_millis(400);
    let subscriptions = PeerSubscriptions::new(me, Timing { silence, ..QUICK });
    let hold = subscriptions.hold(&descriptor(port), SharedKind::Machine, meter());
    assert!(
        becomes(|| matches!(*hold.state().borrow(), Some(PeerState::Live(_)))).await,
        "the peer's one frame is live: {:?}",
        hold.state().borrow()
    );
    assert!(
        becomes(|| is(&hold, &PeerState::Disconnected)).await,
        "a peer silent past the limit reads as disconnected: {:?}",
        hold.state().borrow()
    );
    assert!(
        becomes(|| opens.load(Ordering::SeqCst) >= 2).await,
        "the silent peer is dialed again"
    );
}

fn frame(verb: &str, payload: Value) -> Command {
    Command {
        id: 0,
        verb: verb.to_owned(),
        payload,
    }
}

#[test]
fn a_machine_frame_keeps_the_history_and_the_counted_views_sent_before() {
    let mut kept = Map::new();
    let mut first = frame(
        "machine.view",
        json!({ "views": {
        "performance": { "cpu": 1, "history": { "hour": [] } },
        "top": { "rows": [{ "pid": 7 }] },
        "ports": { "rows": [{ "port": 5173 }] },
    } }),
    );
    SharedKind::Machine.carry(&mut kept, &mut first);
    let mut later = frame(
        "machine.view",
        json!({ "views": { "performance": { "cpu": 2 } } }),
    );
    SharedKind::Machine.carry(&mut kept, &mut later);
    assert_eq!(
        later.payload,
        json!({ "views": {
            "performance": { "cpu": 2, "history": { "hour": [] } },
            "top": { "rows": [{ "pid": 7 }] },
            "ports": { "rows": [{ "port": 5173 }] },
        } })
    );
}

/// The peer's channel ended after the first two frames, and opened again.
#[test]
fn a_containers_frame_is_the_sum_of_those_before() {
    let mut kept = Map::new();
    let mut heard = |verb, payload| {
        let mut frame = frame(verb, payload);
        SharedKind::Containers.carry(&mut kept, &mut frame);
        if verb == "containers.load" {
            SharedKind::Containers.reopen(&mut kept);
        }
        frame.payload
    };
    let load = json!({ "at_ms": 1 });
    heard("containers.dirty", json!({ "engine": "e1" }));
    assert_eq!(
        heard("containers.load", load.clone()),
        json!({ "changes": { "e1": 1 }, "load": load }),
        "the change is not lost behind the load"
    );
    heard("containers.dirty", json!({ "engine": null }));
    assert_eq!(
        heard("containers.dirty", json!({ "engine": "e1" })),
        json!({ "changes": { "": 1, "e1": 2 } }),
        "the counts go on in the next open, and the load is old"
    );
}

#[tokio::test]
async fn two_kinds_have_their_own_channel_to_a_peer() {
    let peer = peer().await;
    let subscriptions = subscriptions();
    let d = descriptor(peer.port);
    let machine = subscriptions.hold(&d, SharedKind::Machine, meter());
    let containers = subscriptions.hold(&d, SharedKind::Containers, Value::Null);
    let says = |hold: &SubscriptionHold, field: &str| match &*hold.state().borrow() {
        Some(PeerState::Live(frame)) => frame.payload.get(field).is_some(),
        _ => false,
    };
    assert!(
        becomes(|| says(&machine, "daemons") && says(&containers, "changes")).await,
        "each hold reads its own kind: {:?} {:?}",
        machine.state().borrow(),
        containers.state().borrow()
    );
    assert_eq!(subscriptions.upstreams(), 2, "one channel for each kind");
}
