//! What a peer that is slow, that is not the one it should be or that gives no list does
//! to the joined list.

use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering};
use std::sync::Arc;
use std::time::Duration;

use axum::body::Body;
use axum::extract::ws::WebSocketUpgrade;
use axum::http::StatusCode;
use axum::response::IntoResponse as _;
use axum::routing::{get, MethodRouter};
use axum::{Json, Router};
use ralphy_daemon::peer::PEER_PROTOCOL_VERSION;
use serde_json::{json, Value};
use tokio::sync::watch;

use crate::live::{list_channel, listen, next, wait_until, PATIENCE, QUIET};
use crate::page::Channel;
use crate::peers::{closed_port, follow, hosts, joined, main_daemon, stand_in, stand_in_saying};
use crate::peers::{NEWER, OLD, OTHER, PEER, REFUSING};
use crate::{later, Fake, DAEMON_ID};

/// The list of a peer with no engine, and how often it was read.
fn counted_list(of: &str) -> (Router, Arc<AtomicUsize>) {
    let asked = Arc::new(AtomicUsize::new(0));
    let count = Arc::clone(&asked);
    let list = json!({ "daemons": [{ "daemon": of, "state": "on", "engines": [] }] });
    let list = get(move || async move {
        count.fetch_add(1, Ordering::SeqCst);
        Json(list)
    });
    (Router::new().route("/api/containers", list), asked)
}

fn hello(id: &str, version: u32) -> MethodRouter {
    let hello = json!({ "daemon_id": id, "protocol_version": version });
    get(move || async move { Json(hello) })
}

#[tokio::test]
async fn a_peer_is_read_only_after_it_says_who_it_is() {
    let own = Fake::new("docker", "1.44");
    let (good, asked_good) = counted_list(PEER);
    let (hangs, asked_hangs) = counted_list(OTHER);
    let (stranger, asked_stranger) = counted_list(OLD);
    let silent = get(std::future::pending::<StatusCode>);
    let peers = [
        (PEER, stand_in(PEER, good).await),
        (OTHER, stand_in_saying(silent, hangs).await),
        (OLD, stand_in(DAEMON_ID, stranger).await),
    ];
    let (reply, unanswered) = joined(&main_daemon(&own, &peers)).await;
    let wanted = [
        json!([DAEMON_ID, "on", 1]),
        json!([PEER, "on", 0]),
        json!([OTHER, "no-answer", 0]),
        json!([OLD, "no-answer", 0]),
    ];
    assert_eq!(hosts(&reply), wanted, "{reply}");
    assert_eq!(unanswered, format!("{OTHER},{OLD}"));
    let asked = [asked_good, asked_hangs, asked_stranger];
    let asked = asked.map(|count| count.load(Ordering::SeqCst) > 0);
    assert_eq!(asked, [true, false, false]);
}

/// The answer begins and never ends.
#[tokio::test]
async fn one_peer_holds_the_list_for_12_seconds_at_most() {
    let asked = Arc::new(AtomicUsize::new(0));
    let count = Arc::clone(&asked);
    let slow = get(move || async move {
        // The head comes late, so its time is not free for the body.
        tokio::time::sleep(Duration::from_secs(6)).await;
        count.fetch_add(1, Ordering::SeqCst);
        let never = futures_util::stream::pending::<std::io::Result<Vec<u8>>>();
        Body::from_stream(never).into_response()
    });
    let started = Arc::new(AtomicBool::new(false));
    let is_started = Arc::clone(&started);
    let slow = slow.layer(axum::middleware::from_fn(
        move |request, next: axum::middleware::Next| {
            is_started.store(true, Ordering::SeqCst);
            next.run(request)
        },
    ));
    let slow = stand_in(PEER, Router::new().route("/api/containers", slow)).await;
    let own = Fake::new("docker", "1.44");
    let main = main_daemon(&own, &[(PEER, slow)]);
    let done = watch::Sender::new(false);
    let read = async {
        let (_, reply) = main.get("/api/containers", None).await;
        done.send_replace(true);
        reply
    };
    let clock = async {
        wait_until("the peer is asked", || started.load(Ordering::SeqCst)).await;
        later(6).await;
        wait_until("the head is sent", || asked.load(Ordering::SeqCst) > 0).await;
        later(3).await;
        tokio::time::sleep(QUIET).await;
        let early = *done.borrow();
        later(3).await;
        tokio::time::sleep(QUIET).await;
        (early, *done.borrow())
    };
    let (reply, after) = tokio::join!(read, clock);
    assert_eq!(after, (false, true), "it waits 12 s");
    assert_eq!(hosts(&reply)[1], json!([PEER, "no-answer", 0]), "{reply}");
}

#[tokio::test]
async fn a_peer_that_answered_says_why_it_has_no_list() {
    let own = Fake::new("docker", "1.44");
    let refuses = || get(|| async { StatusCode::UNAUTHORIZED });
    let late = Router::new().route("/api/containers", refuses());
    let none = Router::new;
    let peers = [
        (PEER, stand_in(PEER, late).await),
        (
            OLD,
            stand_in_saying(hello(OLD, PEER_PROTOCOL_VERSION - 1), none()).await,
        ),
        (
            NEWER,
            stand_in_saying(hello(NEWER, PEER_PROTOCOL_VERSION + 1), none()).await,
        ),
        (REFUSING, stand_in_saying(refuses(), none()).await),
    ];
    let (reply, unanswered) = joined(&main_daemon(&own, &peers)).await;
    let wanted = [
        json!([PEER, "token-refused", 0]),
        json!([OLD, "needs-update", 0]),
        json!([NEWER, "newer", 0]),
        json!([REFUSING, "token-refused", 0]),
    ];
    let of_peers = hosts(&reply).split_off(1);
    assert_eq!(of_peers, wanted, "{reply}");
    assert_eq!(unanswered, "", "each of them answered");
}

/// The daemons that `page` is told to read again within a moment, but not this one.
async fn told(page: &mut Channel) -> Vec<Value> {
    let mut daemons = Vec::new();
    while let Some(frame) = next(page, "containers.dirty", QUIET).await {
        if frame.get("daemon") != Some(&json!(DAEMON_ID)) {
            daemons.push(frame);
        }
    }
    daemons
}

#[tokio::test]
async fn a_connected_peer_that_gave_no_list_is_read_again() {
    let works = Arc::new(AtomicBool::new(false));
    let is_well = Arc::clone(&works);
    let list = get(move || async move {
        if is_well.load(Ordering::SeqCst) {
            Json(json!({ "daemons": [{ "daemon": PEER, "state": "on", "engines": [] }] }))
                .into_response()
        } else {
            StatusCode::INTERNAL_SERVER_ERROR.into_response()
        }
    });
    let upgrade = get(|upgrade: WebSocketUpgrade| async move {
        upgrade.on_upgrade(|socket| follow(socket, Arc::default()))
    });
    let routes = Router::new().route("/api/containers", list);
    let peer = stand_in(PEER, routes.route("/ws", upgrade)).await;
    let own = Fake::new("docker", "1.44");
    let main = main_daemon(&own, &[(PEER, peer), (OTHER, closed_port().await)]);
    let mut page = list_channel(listen(&main).await).await;
    let load = next(&mut page, "containers.load", PATIENCE).await;
    assert!(load.is_some(), "the peer is connected");
    told(&mut page).await;

    let again = [json!({ "daemon": PEER, "engine": null })];
    for (early, rest) in [(3, 2), (7, 3)] {
        let reply = main.containers().await;
        let state = [&reply["daemons"][1]["state"], &reply["daemons"][2]["state"]];
        assert_eq!(state, ["no-answer", "no-answer"], "{reply}");
        // The page's channel hears of the read before the clock moves.
        tokio::time::sleep(Duration::from_millis(200)).await;
        later(early).await;
        assert_eq!(told(&mut page).await, [json!(null); 0], "after {early} s");
        later(rest).await;
        assert_eq!(told(&mut page).await, again, "after {rest} s more");
    }
    main.containers().await;
    works.store(true, Ordering::SeqCst);
    main.containers().await;
    for _ in 0..3 {
        later(8).await;
        assert_eq!(told(&mut page).await, [json!(null); 0], "a read worked");
    }
}
