//! A shell in a container of a peer, and the words of the peer's engine.

use axum::body::Body;
use axum::http::{header, Request};
use ralphy_daemon::peer::NudgeSpec;
use serde_json::{json, Value};

use super::{on, stop, Link};
use crate::detail::database;
use crate::live::{listen, next, wait_until, DOCKER, PATIENCE, QUIET};
use crate::lost::Lines;
use crate::operations::lines_of;
use crate::page::{self, Channel};
use crate::peers::{
    closed_port, descriptor, main_daemon, name_peer, peer, serve_peer, PEER, TOKEN,
};
use crate::said::{failing, stored, WORDS};
use crate::shell::{self, custody, refused, shown_until, type_in, with_bearer};
use crate::{later, Fake, DAEMON_ID};

fn shell_of_the_peer() -> Value {
    let shell = json!({ "engine": DOCKER, "container": database() });
    json!({ "console": 1, "daemon": PEER, "engine_shell": shell })
}

/// The page of a shell on the peer whose client runs, and its session there.
async fn opened(port: u16) -> (Channel, u64) {
    let mut page = page::console(port, shell_of_the_peer()).await;
    let session = next(&mut page, "session-open", PATIENCE).await;
    let session = session.expect("the shell opens");
    assert_eq!(session.get("daemon_id"), Some(&json!(PEER)), "{session}");
    shown_until(&mut page, "READY").await;
    let id = session.get("session").and_then(Value::as_u64);
    (page, id.expect("a session has an ID"))
}

/// A free console of a WSL peer runs on this machine; its engine does not.
#[tokio::test]
async fn a_container_shell_on_a_wsl_peer_is_relayed() {
    let (own, theirs) = (Fake::new("docker", "1.44"), Fake::new("docker", "1.44"));
    let (peer, port) = serve_peer(shell::search(&theirs)).await;
    let main = main_daemon(&own, &[]);
    let mut wsl = descriptor(PEER, port);
    wsl.nudge = Some(NudgeSpec {
        distro: "ralphy-check-none".to_owned(),
        unit: String::new(),
    });
    name_peer(&main, &wsl);
    let (mut page, id) = opened(listen(&main).await).await;
    type_in(&mut page, b"a").await;
    wait_until("the client reads", || theirs.count("client typed 97") == 1).await;
    let (_, here) = main.get("/api/sessions?local=1", None).await;
    assert_eq!(here, json!([]), "no session of this machine");
    assert_eq!(lines_of(&main, "console_launch"), [json!(null); 0]);
    let lines = lines_of(&peer, "console_launch");
    assert_eq!(lines.len(), 1, "{lines:?}");
    assert_eq!(lines[0]["relayed_by"], DAEMON_ID, "{lines:?}");

    let close = format!("/api/sessions/close?id={id}&daemon={PEER}");
    let close = Request::post(close).header(header::HOST, "127.0.0.1");
    let (_, closed) = main.send(close.body(Body::empty())).await;
    assert_eq!(closed["closed"], true, "{closed}");
    let end = next(&mut page, "session-end", PATIENCE).await;
    assert_eq!(end.expect("the page hears it")["reason"], "child-exited");
    assert_eq!(custody(&peer)["consoles"], json!([]), "it is cleaned up");
}

#[tokio::test]
async fn a_shell_on_a_peer_that_lost_its_page_ends_there() {
    for link_drops in [false, true] {
        let (own, theirs) = (Fake::new("docker", "1.44"), Fake::new("docker", "1.44"));
        let (peer, port) = serve_peer(shell::search(&theirs)).await;
        let link = Link::to(port).await;
        let main = main_daemon(&own, &[(PEER, link.port)]);
        let (page, _) = opened(listen(&main).await).await;
        let kept = if link_drops {
            link.drop_it();
            Some(page)
        } else {
            drop(page);
            None
        };
        tokio::time::sleep(QUIET).await;
        later(14 * 60).await;
        tokio::time::sleep(QUIET).await;
        assert_ne!(
            custody(&peer)["consoles"],
            json!([]),
            "a page can come back"
        );
        later(61).await;
        let is_ended = || custody(&peer)["consoles"] == json!([]);
        wait_until("the shell ends on the peer", is_ended).await;
        drop(kept);
    }
}

#[tokio::test]
async fn a_shell_that_is_not_sent_has_its_line_here() {
    let own = Fake::new("docker", "1.44");
    let main = main_daemon(&own, &[(PEER, closed_port().await)]);
    let mut page = page::console(listen(&main).await, shell_of_the_peer()).await;
    let end = next(&mut page, "session-end", PATIENCE).await;
    assert!(end.is_some(), "the page hears why");
    let lines = lines_of(&main, "console_launch");
    let [line] = lines.as_slice() else {
        panic!("one line: {lines:?}");
    };
    let said = ["peer", "engine", "target", "agent"].map(|name| line[name].clone());
    let wanted = [PEER, DOCKER, &database(), "console"].map(|text| json!(text));
    assert_eq!(said, wanted, "{line}");
    assert_eq!(line.get("repo"), None, "{line}");
}

#[test]
fn the_words_of_a_peers_engine_reach_no_bearer() {
    Lines::of_every_thread(tracing::Level::TRACE, words_reach_no_bearer);
}

async fn words_reach_no_bearer(lines: Lines) {
    let own = Fake::new("docker", "1.44");
    let theirs = failing("/containers/{id}/stop");
    let (peer, port) = peer(&theirs).await;
    let main = main_daemon(&own, &[(PEER, port)]);
    let bearer = format!("Bearer {TOKEN}");
    let rows = [
        (vec![], Some(WORDS)),
        (vec![("authorization", bearer.as_str())], None),
    ];
    for (headers, words) in rows {
        let reply = stop(&main, "/api/command", on(PEER), &headers).await;
        assert_eq!(reply.get("status"), Some(&json!("error")), "{reply}");
        let said = reply.get("engine_text").and_then(Value::as_str);
        assert_eq!(said, words, "{reply}");
    }
    let mut kept = stored(main.store.path()) + &stored(peer.store.path());

    // The cleanup of the shell fails, and the end of the session says why.
    let theirs = failing("/exec/2/start");
    let (peer, port) = serve_peer(shell::search(&theirs)).await;
    let main = main_daemon(&own, &[(PEER, port)]);
    let main_port = listen(&main).await;
    let (mut page, id) = opened(main_port).await;
    let watch = json!({ "id": id, "daemon": PEER, "watch": 1 });
    let mut again = page::console(main_port, watch.clone()).await;
    let machine = with_bearer(main_port, TOKEN).await;
    let mut machine = Channel::open(machine, "console", watch).await;
    for watcher in [&mut again, &mut machine] {
        let joined = next(watcher, "session-open", PATIENCE).await;
        assert!(joined.is_some(), "it watches the shell");
    }
    type_in(&mut page, b"quit\r").await;
    shown_until(&mut page, "may still run in the container.").await;
    for (client, words) in [(page, Some(WORDS)), (again, Some(WORDS)), (machine, None)] {
        let mut client = client;
        let end = next(&mut client, "session-end", PATIENCE).await;
        let end = end.expect("each client hears the end");
        let said = end.get("engine_text").and_then(Value::as_str);
        assert_eq!(said, words, "{end}");
    }
    let machine = with_bearer(main_port, TOKEN).await;
    let machine = Channel::open(machine, "console", shell_of_the_peer()).await;
    let [code, _] = refused(machine).await;
    assert_eq!(code, "containers-operator-only", "a bearer opens no shell");

    kept += &(stored(main.store.path()) + &stored(peer.store.path()));
    let log = lines.text();
    assert!(log.contains("may still run"), "the log has the failure");
    for said in ["rootlessport", "59208"] {
        assert!(!log.contains(said), "{said} in the log: {log}");
        assert!(!kept.contains(said), "{said} in a store: {kept}");
    }
}
