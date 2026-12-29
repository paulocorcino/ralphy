//! The containers of the peers: a main daemon, the daemons of its peer store, and
//! stand-ins for peers that a daemon of this version cannot be.

use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::Arc;
use std::time::Duration;

use axum::extract::ws::{Message, WebSocket, WebSocketUpgrade};
use axum::http::{header, Request, StatusCode};
use axum::routing::{get, MethodRouter};
use axum::{Json, Router};
use ralphy_containers::{EngineSearch, Limits};
use ralphy_daemon::auth::{AuthPolicy, AuthState};
use ralphy_daemon::epoch::SessionEpoch;
use ralphy_daemon::peer::{write_descriptor, PeerDescriptor, PEER_PROTOCOL_VERSION};
use ralphy_daemon::protocol::{self, Command, Frame};
use serde_json::{json, Value};
use tower::ServiceExt as _;

use crate::detail::database;
use crate::live::{
    list_channel, listen, next, next_load_of, only_events, wait_until, DOCKER, PATIENCE, QUIET,
};
use crate::page::{self, Channel};
use crate::{later, Daemon, Fake, DAEMON_ID};

pub(crate) const PEER: &str = "01ARZ3NDEKTSV4RRFFQ69G5FB1";
pub(crate) const OTHER: &str = "01ARZ3NDEKTSV4RRFFQ69G5FB2";
pub(crate) const OLD: &str = "01ARZ3NDEKTSV4RRFFQ69G5FB3";
pub(crate) const NEWER: &str = "01ARZ3NDEKTSV4RRFFQ69G5FB4";
pub(crate) const REFUSING: &str = "01ARZ3NDEKTSV4RRFFQ69G5FB5";
pub(crate) const TOKEN: &str = "peer-token";

/// A daemon that a peer descriptor leads to, with the engine `engine`.
pub(crate) async fn peer(engine: &Fake) -> (Daemon, u16) {
    let limits = Limits {
        watch: only_events(),
        idle: Duration::from_millis(300),
        ..Limits::default()
    };
    serve_peer(EngineSearch::of([engine.place()], Daemon::patient(&limits))).await
}

/// A daemon that a peer descriptor leads to, which looks for engines with `search`.
pub(crate) async fn serve_peer(search: EngineSearch) -> (Daemon, u16) {
    let policy = AuthPolicy::Bearer(TOKEN.to_owned());
    let auth = AuthState::fixed(policy, SessionEpoch::in_memory_detached());
    let store = tempfile::tempdir().expect("this test needs a temp dir");
    let daemon = Daemon::named(PEER, store, search, auth);
    let port = listen(&daemon).await;
    (daemon, port)
}

/// A daemon whose peer store names `peers`, by ID and port.
pub(crate) fn main_daemon(engine: &Fake, peers: &[(&str, u16)]) -> Daemon {
    let limits = Limits {
        watch: only_events(),
        ..Limits::default()
    };
    let daemon = Daemon::with_limits([engine.place()], AuthState::localhost(), &limits);
    for (id, port) in peers {
        name_peer(&daemon, &descriptor(id, *port));
    }
    daemon
}

pub(crate) fn descriptor(id: &str, port: u16) -> PeerDescriptor {
    PeerDescriptor {
        daemon_id: id.to_owned(),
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

/// Puts a peer in the store of `daemon`.
pub(crate) fn name_peer(daemon: &Daemon, peer: &PeerDescriptor) {
    write_descriptor(daemon.store.path(), peer).expect("the descriptor is written");
}

/// A port with no listener.
pub(crate) async fn closed_port() -> u16 {
    let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await;
    let address = listener.expect("bind a local port").local_addr();
    address.expect("read the address").port()
}

/// A peer that says it is `id` and has the routes `routes` only.
pub(crate) async fn stand_in(id: &str, routes: Router) -> u16 {
    let hello = json!({ "daemon_id": id, "protocol_version": PEER_PROTOCOL_VERSION });
    stand_in_saying(get(move || async move { Json(hello) }), routes).await
}

/// A peer that answers `hello` to who it is, and has the routes `routes` only.
pub(crate) async fn stand_in_saying(hello: MethodRouter, routes: Router) -> u16 {
    let routes = routes.route("/api/peer/hello", hello);
    let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await;
    let listener = listener.expect("bind a local port");
    let port = listener.local_addr().expect("read the address").port();
    tokio::spawn(async move { axum::serve(listener, routes).await.expect("serve the test") });
    port
}

/// The joined reply, and the peers that its header names.
pub(crate) async fn joined(daemon: &Daemon) -> (Value, String) {
    let request = Request::get("/api/containers").header(header::HOST, "127.0.0.1");
    let request = request.body(axum::body::Body::empty()).expect("a request");
    let reply = daemon.router.clone().oneshot(request).await;
    let reply = reply.expect("the router answers");
    let unanswered = reply.headers().get("x-ralphy-unanswered");
    let unanswered = unanswered.map_or_default(|names| {
        let names = names.to_str().expect("the names are text");
        names.to_owned()
    });
    (daemon.containers().await, unanswered)
}

/// The ID and the state of each daemon, and how many engines it has.
pub(crate) fn hosts(reply: &Value) -> Vec<Value> {
    let daemons = reply["daemons"].as_array().expect("a list of daemons");
    let count = |row: &Value| row["engines"].as_array().map_or(0, Vec::len);
    let row = |row: &Value| json!([row["daemon"], row["state"], count(row)]);
    daemons.iter().map(row).collect()
}

#[tokio::test]
async fn a_silent_peer_is_named_and_the_rest_is_listed() {
    let (own, theirs) = (Fake::new("docker", "1.44"), Fake::new("podman", "1.40"));
    let (_peer, port) = peer(&theirs).await;
    let main = main_daemon(&own, &[(PEER, port), (OTHER, closed_port().await)]);
    let (reply, unanswered) = joined(&main).await;
    let wanted = [
        json!([DAEMON_ID, "on", 1]),
        json!([PEER, "on", 1]),
        json!([OTHER, "no-answer", 0]),
    ];
    assert_eq!(hosts(&reply), wanted, "{reply}");
    assert_eq!(unanswered, OTHER);
    let engine = &reply["daemons"][1]["engines"][0];
    assert_eq!(engine["kind"], "podman", "{reply}");
    assert_ne!(engine["containers"], json!([]), "{reply}");
}

#[tokio::test]
async fn a_peer_without_the_route_says_so() {
    let own = Fake::new("docker", "1.44");
    let main = main_daemon(&own, &[(OLD, stand_in(OLD, Router::new()).await)]);
    let (reply, unanswered) = joined(&main).await;
    assert_eq!(hosts(&reply)[1], json!([OLD, "needs-update", 0]), "{reply}");
    assert_eq!(unanswered, "", "it answered");
}

/// The WSL peer reaches the Docker Desktop of this machine.
#[tokio::test]
async fn the_joined_reply_keeps_its_shape() {
    let own = Fake::new("docker", "1.44");
    let daemon = Daemon::new([own.place()], AuthState::localhost());
    let mut reached = daemon.containers().await["daemons"][0]["engines"][0].take();
    reached["runs_here"] = json!(false);
    let podman = Fake::new("podman", "1.40");
    let podman = Daemon::new([podman.place()], AuthState::localhost());
    let podman = podman.containers().await["daemons"][0]["engines"][0].take();
    let row = json!({ "daemon": PEER, "state": "on", "engines": [reached, podman] });
    let answer = get(move || async move { Json(json!({ "daemons": [row] })) });
    let wsl = stand_in(PEER, Router::new().route("/api/containers", answer)).await;
    let old = stand_in(OLD, Router::new()).await;
    let newer = json!({ "daemon_id": NEWER, "protocol_version": PEER_PROTOCOL_VERSION + 1 });
    let newer = get(move || async move { Json(newer) });
    let refusing = get(|| async { StatusCode::UNAUTHORIZED });
    let peers = [
        (PEER, wsl),
        (OTHER, closed_port().await),
        (OLD, old),
        (NEWER, stand_in_saying(newer, Router::new()).await),
        (REFUSING, stand_in_saying(refusing, Router::new()).await),
    ];
    let (reply, _) = joined(&main_daemon(&own, &peers)).await;
    assert_eq!(reply["daemons"][1]["also_here"], json!([DOCKER]), "{reply}");
    crate::golden::check("api-containers--fleet", reply, &[]);
}

#[tokio::test]
async fn a_refresh_makes_a_new_search_on_every_peer() {
    let (own, theirs) = (Fake::new("docker", "1.44"), Fake::new("docker", "1.44"));
    let (_peer, port) = peer(&theirs).await;
    let main = main_daemon(&own, &[(PEER, port)]);
    main.containers().await;
    main.containers().await;
    assert_eq!(theirs.asked("/info"), 1, "the peer keeps its search");
    main.get("/api/containers?fresh=1", None).await;
    assert_eq!(theirs.asked("/info"), 2);
}

fn detail_of(daemon: &str) -> String {
    let id = database();
    format!("/api/containers/detail?daemon={daemon}&engine={DOCKER}&id={id}")
}

#[tokio::test]
async fn a_detail_read_is_answered_by_its_peer() {
    let (own, theirs) = (Fake::new("docker", "1.44"), Fake::new("docker", "1.44"));
    let (_peer, port) = peer(&theirs).await;
    let main = main_daemon(&own, &[(PEER, port), (OTHER, closed_port().await)]);

    let (status, reply) = main.get(&detail_of(PEER), None).await;
    assert_eq!(status, StatusCode::OK, "{reply}");
    let said = (&reply["daemon"], &reply["state"]);
    assert_eq!(said, (&json!(PEER), &json!("ready")), "{reply}");
    assert_eq!(reply["container"]["id"], json!(database()), "{reply}");

    let bad = detail_of(PEER).replace(&database(), "shop-db-1");
    let asked = theirs.asked("/");
    let refused = [
        (bad, StatusCode::BAD_REQUEST),
        (detail_of(OLD), StatusCode::NOT_FOUND),
        (detail_of(OTHER), StatusCode::BAD_GATEWAY),
    ];
    for (path, wanted) in refused {
        let (status, reply) = main.get(&path, None).await;
        assert_eq!(status, wanted, "{path}: {reply}");
    }
    assert_eq!(theirs.asked("/"), asked, "a refused read asks no engine");
    assert_eq!(own.log(), "", "the engine of the main daemon is not asked");
}

#[tokio::test]
async fn the_words_of_a_peers_engine_reach_the_page() {
    let words = "permission denied on /var/lib/docker";
    let says = json!({ "message": words }).to_string();
    let list = Fake::new("docker", "1.44").with("--status", "/containers/json=500");
    let one = format!("/containers/{}/json=500", database());
    let one = Fake::new("docker", "1.44").with("--status", &one);
    let own = Fake::new("docker", "1.44");
    let rows = [
        (list, "/api/containers".to_owned(), "/daemons/1/engines/0"),
        (one, detail_of(PEER), "/failure"),
    ];
    for (engine, path, place) in rows {
        let engine = engine.with("--says", &says);
        let (_peer, port) = peer(&engine).await;
        let (_, reply) = main_daemon(&own, &[(PEER, port)]).get(&path, None).await;
        let said = reply.pointer(place).map(|failure| &failure["engine_text"]);
        assert_eq!(said, Some(&json!(words)), "{path}: {reply}");
    }
}

#[tokio::test]
async fn a_page_hears_of_the_engines_of_a_peer() {
    let (own, theirs) = (Fake::new("docker", "1.44"), Fake::new("docker", "1.44"));
    let (_peer, port) = peer(&theirs).await;
    let main = main_daemon(&own, &[(PEER, port)]);
    let mut page = list_channel(listen(&main).await).await;
    wait_until("the peer is watched", || theirs.count("streaming") > 0).await;
    while next(&mut page, "containers.dirty", QUIET).await.is_some() {}

    theirs.say(&[r#"{"Type":"container","Action":"start","Actor":{"ID":"c1"}}"#]);
    let told = next(&mut page, "containers.dirty", PATIENCE).await;
    assert_eq!(told, Some(json!({ "daemon": PEER, "engine": DOCKER })));
}

/// A main daemon gets the first frame with no engine event, so it knows that the
/// peer is back.
#[tokio::test]
async fn an_open_of_a_main_daemon_hears_of_this_daemon_only() {
    let (own, theirs) = (Fake::new("docker", "1.44"), Fake::new("docker", "1.44"));
    let (_peer, port) = peer(&theirs).await;
    let main = main_daemon(&own, &[(PEER, port)]);
    let socket = page::connect(listen(&main).await).await;
    let ask = json!({ "level": "list", "own": true });
    let mut channel = Channel::open(socket, "containers", ask).await;
    for engine in [Value::Null, json!(DOCKER)] {
        let told = next(&mut channel, "containers.dirty", PATIENCE).await;
        assert_eq!(told, Some(json!({ "daemon": DAEMON_ID, "engine": engine })));
    }
    let more = next(&mut channel, "containers.dirty", QUIET).await;
    assert_eq!(more, None);
    assert_eq!(theirs.log(), "", "the peer is not asked");
}

/// Refuses each open, as a peer that is older than the channel.
async fn refuse(mut socket: WebSocket) {
    while let Some(Ok(message)) = socket.recv().await {
        let Message::Binary(_) = message else {
            continue;
        };
        let closed = Command {
            id: 0,
            verb: "channel.closed".to_owned(),
            payload: json!({ "channel": 1, "reason": "refused" }),
        };
        let closed = protocol::encode(&Frame::Command(closed));
        if socket.send(Message::Binary(closed.into())).await.is_err() {
            return;
        }
    }
}

#[tokio::test]
async fn a_peer_without_the_channel_is_read_every_30_seconds() {
    let upgrade = get(|upgrade: WebSocketUpgrade| async move { upgrade.on_upgrade(refuse) });
    let old = stand_in(OLD, Router::new().route("/ws", upgrade)).await;
    let own = Fake::new("docker", "1.44");
    let main = main_daemon(&own, &[(OLD, old)]);
    let mut page = list_channel(listen(&main).await).await;
    let of_the_peer = json!({ "daemon": OLD, "engine": null });
    let mut told = Vec::new();
    while let Some(frame) = next(&mut page, "containers.dirty", QUIET).await {
        told.push(frame);
    }
    assert!(!told.contains(&of_the_peer), "the page read it: {told:?}");
    // The page answers a ping between the steps.
    later(16).await;
    assert_eq!(next(&mut page, "containers.dirty", QUIET).await, None);
    later(16).await;
    let told = next(&mut page, "containers.dirty", PATIENCE).await;
    assert_eq!(told, Some(of_the_peer));
}

/// What a stand-in peer saw on its page sockets.
#[derive(Debug, Default)]
pub(crate) struct Sockets {
    opened: AtomicUsize,
    ended: AtomicUsize,
}

/// Sends one load frame on each `containers` channel that asks for the peer's own
/// list, and beats until the socket ends.
pub(crate) async fn follow(mut socket: WebSocket, seen: Arc<Sockets>) {
    let mut beat = tokio::time::interval(Duration::from_secs(1));
    loop {
        let message = tokio::select! {
            message = socket.recv() => message,
            _ = beat.tick() => {
                let ping = socket.send(Message::Ping(Vec::new().into())).await;
                if ping.is_err() {
                    break;
                }
                continue;
            }
        };
        let Some(Ok(message)) = message else { break };
        let Message::Binary(bytes) = message else {
            continue;
        };
        let Ok(Frame::Command(open)) = protocol::decode(&bytes) else {
            continue;
        };
        if open.verb != "channel.open" {
            continue;
        }
        let wanted = json!({ "channel": 1, "kind": "containers", "level": "list", "own": true });
        assert_eq!(open.payload, wanted);
        seen.opened.fetch_add(1, Ordering::SeqCst);
        let load = Command {
            id: 0,
            verb: "containers.load".to_owned(),
            payload: json!({ "daemon": null, "at_ms": 7, "engines": [] }),
        };
        for piece in protocol::cut(1, &protocol::encode(&Frame::Command(load))) {
            let piece = Message::Binary(protocol::encode(&piece).into());
            socket.send(piece).await.expect("the socket is open");
        }
    }
    seen.ended.fetch_add(1, Ordering::SeqCst);
}

#[tokio::test]
async fn a_peer_is_read_only_while_a_page_holds_it() {
    let seen = Arc::<Sockets>::default();
    let kept = Arc::clone(&seen);
    let upgrade = get(move |upgrade: WebSocketUpgrade| {
        let seen = Arc::clone(&kept);
        async move { upgrade.on_upgrade(move |socket| follow(socket, seen)) }
    });
    let peer = stand_in(PEER, Router::new().route("/ws", upgrade)).await;
    let own = Fake::new("docker", "1.44");
    let main = main_daemon(&own, &[(PEER, peer)]);
    let port = listen(&main).await;
    let sockets = || {
        let count = |of: &AtomicUsize| of.load(Ordering::SeqCst);
        (count(&seen.opened), count(&seen.ended))
    };
    tokio::time::sleep(QUIET).await;
    assert_eq!(sockets(), (0, 0), "with no page, the peer is not asked");

    let load = json!({ "daemon": PEER, "at_ms": 7, "engines": [] });
    let mut pages = [list_channel(port).await, list_channel(port).await];
    for page in &mut pages {
        let told = next_load_of(page, PEER).await;
        assert_eq!(told.as_ref(), Some(&load), "each page gets the last load");
    }
    assert_eq!(sockets(), (1, 0), "two pages share one upstream");

    let [mut first, mut second] = pages;
    first.close(None).await.expect("the page closes");
    second.close(None).await.expect("the page closes");
    tokio::time::sleep(QUIET).await;
    assert_eq!(sockets(), (1, 0), "the upstream lingers");
    later(31).await;
    wait_until_ended(&seen).await;
    assert_eq!(sockets(), (1, 1), "the upstream is not opened again");
}

async fn wait_until_ended(seen: &Sockets) {
    let ended = || seen.ended.load(Ordering::SeqCst) > 0;
    wait_until("the upstream ends", ended).await;
}
