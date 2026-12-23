//! The `detail` level of the `machine` channel: one daemon's view on screen,
//! and a peer's view through the shared peer subscription.

use std::sync::{Arc, Mutex};
use std::time::Duration;

use axum::extract::ws::{Message, WebSocket, WebSocketUpgrade};
use ralphy_daemon::peer::{write_descriptor, PeerDescriptor, PEER_PROTOCOL_VERSION};
use ralphy_daemon::protocol::{self, Command, Frame};
use serde_json::{json, Value};
use tokio::net::TcpListener;

use crate::support::{
    connect, next_closed, next_inner, open, send_on, serve, serve_with, Closed, Ws,
};

const CHANNEL: u32 = 1;
const PEER_ID: &str = "01ARZ3NDEKTSV4RRFFQ69G5FB1";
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
        token: "peer-token".to_owned(),
        protocol_version: PEER_PROTOCOL_VERSION,
        tunnel: None,
        nudge: None,
    }
}

/// What the stand-in peer saw: each `machine` open, and the channels open now.
#[derive(Default)]
struct Seen {
    opens: Vec<Value>,
    open_now: usize,
    most_open: usize,
}

type Shared = Arc<Mutex<Seen>>;

fn seen(shared: &Shared) -> std::sync::MutexGuard<'_, Seen> {
    shared.lock().expect("the stand-in's lock")
}

/// A stand-in peer whose handshake passes and which answers each `machine`
/// open with a meter frame, carrying the frame of each asked view, every 300 ms;
/// the first frame of an open carries the performance history, as a peer's does.
async fn stand_in_peer() -> (u16, Shared) {
    let shared = Shared::default();
    let hello = json!({ "daemon_id": PEER_ID, "protocol_version": PEER_PROTOCOL_VERSION });
    let on_ws = Arc::clone(&shared);
    let app = axum::Router::new()
        .route(
            "/api/peer/hello",
            axum::routing::get(move || async move { axum::Json(hello) }),
        )
        .route(
            "/ws",
            axum::routing::get(move |upgrade: WebSocketUpgrade| {
                let shared = Arc::clone(&on_ws);
                async move { upgrade.on_upgrade(move |socket| answer(socket, shared)) }
            }),
        );
    let listener = TcpListener::bind("127.0.0.1:0")
        .await
        .expect("bind a local port");
    let port = listener.local_addr().expect("the bound address").port();
    tokio::spawn(async move {
        axum::serve(listener, app)
            .await
            .expect("serve the stand-in peer");
    });
    (port, shared)
}

/// The meter frame of the stand-in, with a frame for each view of `open`.
fn upstream_frame(open: &Value, first: bool) -> Vec<u8> {
    let views: serde_json::Map<String, Value> = open["views"]
        .as_array()
        .into_iter()
        .flatten()
        .filter_map(Value::as_str)
        .map(|view| {
            let mut frame =
                json!({ "daemon": "local", "state": "live", "view": view, "cpu": 12.0 });
            if let (true, "performance", Some(fields)) = (first, view, frame.as_object_mut()) {
                fields.insert(
                    "history".to_owned(),
                    json!({ "hour": { "at": [1], "cpu": [12.0] } }),
                );
            }
            (view.to_owned(), frame)
        })
        .collect();
    let command = Command {
        id: 0,
        verb: "machine.meter".to_owned(),
        payload: json!({ "daemons": [], "views": views }),
    };
    protocol::encode(&Frame::Command(command))
}

/// Serve one page socket of the stand-in until it ends.
async fn answer(mut socket: WebSocket, shared: Shared) {
    let mut open: Option<Value> = None;
    let mut first = true;
    let mut tick = tokio::time::interval(Duration::from_millis(300));
    loop {
        tokio::select! {
            message = socket.recv() => {
                let Some(Ok(Message::Binary(bytes))) = message else { break };
                let Ok(Frame::Command(command)) = protocol::decode(&bytes) else { continue };
                if command.verb == "channel.open" && open.is_none() {
                    let mut seen = seen(&shared);
                    seen.opens.push(command.payload.clone());
                    seen.open_now += 1;
                    seen.most_open = seen.most_open.max(seen.open_now);
                    open = Some(command.payload);
                } else if command.verb == "channel.close" {
                    break;
                }
            }
            _ = tick.tick() => {
                let Some(open) = &open else { continue };
                let frame = upstream_frame(open, std::mem::take(&mut first));
                for piece in protocol::cut(CHANNEL, &frame) {
                    let bytes = protocol::encode(&piece);
                    if socket.send(Message::Binary(bytes.into())).await.is_err() {
                        break;
                    }
                }
            }
        }
    }
    if open.is_some() {
        seen(&shared).open_now -= 1;
    }
}

/// The next `machine.detail` frame on `CHANNEL` within `within`.
async fn next_detail(ws: &mut Ws, within: Duration) -> Option<Value> {
    let deadline = tokio::time::Instant::now() + within;
    loop {
        let left = deadline.saturating_duration_since(tokio::time::Instant::now());
        let inner = next_inner(ws, CHANNEL, left).await?;
        if let Ok(Frame::Command(pushed)) = protocol::decode(&inner) {
            if pushed.verb == "machine.detail" {
                return Some(pushed.payload);
            }
        }
    }
}

/// Wait until `done` holds for what the stand-in saw.
async fn until(shared: &Shared, done: impl Fn(&Seen) -> bool) -> bool {
    let deadline = tokio::time::Instant::now() + WITHIN;
    while tokio::time::Instant::now() < deadline {
        if done(&seen(shared)) {
            return true;
        }
        tokio::time::sleep(Duration::from_millis(50)).await;
    }
    false
}

/// A page socket with a `detail` channel on the peer's performance.
async fn performance_page(daemon: &crate::support::Daemon) -> Ws {
    let mut ws = connect(daemon).await;
    let fields = json!({ "level": "detail", "daemon": PEER_ID, "view": "performance" });
    open(&mut ws, CHANNEL, "machine", fields).await;
    ws
}

#[tokio::test]
async fn a_peer_detail_goes_through_the_shared_peer_subscription() {
    let (port, shared) = stand_in_peer().await;
    let main = serve_with(|store| {
        write_descriptor(store, &descriptor(port)).expect("write the peer descriptor");
    })
    .await;
    let mut first = performance_page(&main).await;
    let frame = next_detail(&mut first, WITHIN)
        .await
        .expect("the peer's performance reaches the first page");
    assert_eq!(frame["daemon"], PEER_ID, "{frame}");
    assert_eq!(frame["view"], "performance", "{frame}");
    assert_eq!(frame["cpu"], 12.0, "{frame}");
    assert!(
        frame.get("history").is_some(),
        "the first page reads the history"
    );
    let later = next_detail(&mut first, WITHIN)
        .await
        .expect("the first page reads on");
    assert!(
        later.get("history").is_none(),
        "the history passes once: {later}"
    );

    let mut second = performance_page(&main).await;
    let frame = next_detail(&mut second, WITHIN)
        .await
        .expect("the peer's performance reaches the second page");
    assert_eq!(
        frame["history"],
        json!({ "hour": { "at": [1], "cpu": [12.0] } }),
        "a later page reads the history the peer sent once: {frame}"
    );
    {
        let seen = seen(&shared);
        assert_eq!(
            seen.opens.len(),
            1,
            "one upstream for both: {:?}",
            seen.opens
        );
        assert_eq!(seen.opens[0]["views"], json!(["performance"]));
        assert_eq!(seen.opens[0]["level"], "detail");
        assert_eq!(seen.opens[0]["own"], true);
    }

    let view = Command {
        id: 0,
        verb: "view".to_owned(),
        payload: json!({ "view": "summary" }),
    };
    send_on(
        &mut second,
        CHANNEL,
        &protocol::encode(&Frame::Command(view)),
    )
    .await;
    assert!(
        until(&shared, |seen| seen.opens.len() == 2).await,
        "the union changed: the upstream opens again"
    );
    let frame = next_detail(&mut second, WITHIN)
        .await
        .expect("the second page reads the summary");
    assert_eq!(frame["view"], "summary", "{frame}");
    let seen = seen(&shared);
    assert_eq!(seen.opens[1]["views"], json!(["performance", "summary"]));
    assert_eq!(seen.most_open, 1, "never two upstreams at once");
}

#[tokio::test]
async fn an_unknown_view_is_refused() {
    let daemon = serve().await;
    let mut ws = connect(&daemon).await;
    let fields = json!({ "level": "detail", "view": "cpu-hog" });
    open(&mut ws, CHANNEL, "machine", fields).await;
    let closed = next_closed(&mut ws, Duration::from_secs(5)).await;
    assert_eq!(
        closed,
        Some(Closed {
            channel: u64::from(CHANNEL),
            reason: "refused".to_owned(),
        })
    );
}
