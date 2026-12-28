//! The pull of an image: a console of the engine's program that ends with its client.

use ralphy_daemon::auth::{AuthPolicy, AuthState};
use ralphy_daemon::epoch::SessionEpoch;
use serde_json::{json, Value};

use crate::live::{listen, next, wait_until, DOCKER, PATIENCE};
use crate::operations::lines_of;
use crate::page::{self, Channel};
use crate::peers::{closed_port, main_daemon, serve_peer, PEER};
use crate::shell::{custody, refused, search, shown_until, type_in, with_bearer};
use crate::{Daemon, Fake, DAEMON_ID};

const IMAGE: &str = "ghcr.io/shop/app:1.2";

fn open(reference: &str) -> Value {
    json!({ "console": 1, "engine_pull": { "engine": DOCKER, "reference": reference } })
}

/// The page of a pull whose program runs.
async fn opened(port: u16, fields: Value) -> Channel {
    let mut page = page::console(port, fields).await;
    let session = next(&mut page, "session-open", PATIENCE).await;
    let session = session.expect("the pull opens");
    assert_eq!(session.get("name"), Some(&json!(IMAGE)));
    shown_until(&mut page, "READY").await;
    page
}

#[tokio::test]
async fn a_pull_runs_the_program_in_a_console_of_its_own() {
    let engine = Fake::new("docker", "1.44");
    let daemon = Daemon::searching(search(&engine), AuthState::localhost());
    let port = listen(&daemon).await;
    let mut page = opened(port, open(IMAGE)).await;
    let started = format!("client start pull {IMAGE}");
    assert_eq!(engine.count(&started), 1, "{}", engine.log());
    let (_, list) = daemon.get("/api/sessions", None).await;
    assert_eq!(list[0]["ephemeral"], true, "{list}");
    assert_eq!(list[0]["agent"], "pull", "{list}");
    let lines = lines_of(&daemon, "console_launch");
    assert_eq!(lines.len(), 1, "{lines:?}");
    let said = [&lines[0]["engine"], &lines[0]["target"]];
    assert_eq!(said, [DOCKER, IMAGE]);

    type_in(&mut page, b"quit\r").await;
    let end = next(&mut page, "session-end", PATIENCE).await;
    assert_eq!(end.expect("the page hears it")["cause"], "exited");
    assert!(!engine.log().contains("exec "), "there is nothing to end");
    assert_eq!(custody(&daemon)["consoles"], json!([]));

    // Four at the same time, and a place is free again after an end.
    let mut pages = Vec::new();
    for _ in 0..4 {
        pages.push(opened(port, open(IMAGE)).await);
    }
    let [code, _] = refused(page::console(port, open(IMAGE)).await).await;
    assert_eq!(code, "containers-too-many-pulls");
    let mut first = pages.remove(0);
    type_in(&mut first, b"quit\r").await;
    next(&mut first, "session-end", PATIENCE).await;
    opened(port, open(IMAGE)).await;
}

#[tokio::test]
async fn a_bad_image_reference_starts_nothing() {
    // The ADE reads the same table, so a name that its dialog takes opens a console.
    let table = include_str!("../../ui-tests/fixtures/containers/image-references.json");
    let table: Value = serde_json::from_str(table).expect("the table is JSON");
    for (list, fits) in [("good", true), ("bad", false)] {
        let names = table[list].as_array().expect("a list of names");
        assert!(!names.is_empty(), "{list}");
        for name in names {
            let name = name.as_str().expect("a name is a text");
            let parsed = ralphy_containers::ImageReference::parse(name);
            assert_eq!(parsed.is_some(), fits, "{name:?}");
        }
    }
    let engine = Fake::new("docker", "1.44");
    let daemon = Daemon::searching(search(&engine), AuthState::localhost());
    let port = listen(&daemon).await;
    for bad in [
        "",
        "--all-tags",
        "a b",
        "https://ghcr.io/a",
        "me:hunter2@ghcr.io/a",
    ] {
        let [code, _] = refused(page::console(port, open(bad)).await).await;
        assert_eq!(code, "containers-bad-image", "{bad}");
    }
    let mut other = open(IMAGE);
    other["engine_pull"]["engine"] = json!("../x");
    let [code, _] = refused(page::console(port, other).await).await;
    assert_eq!(code, "containers-bad-target");

    let policy = AuthPolicy::Bearer("peer-token".to_owned());
    let auth = AuthState::fixed(policy, SessionEpoch::in_memory_detached());
    let machine = Daemon::searching(search(&engine), auth);
    let socket = with_bearer(listen(&machine).await, "peer-token").await;
    let [code, _] = refused(Channel::open(socket, "console", open(IMAGE)).await).await;
    assert_eq!(code, "containers-operator-only");

    assert_eq!(engine.log(), "", "no engine is asked and no program runs");
    let (_, list) = daemon.get("/api/sessions", None).await;
    assert_eq!(list, json!([]));
    let kept = crate::said::stored(daemon.store.path());
    assert!(!kept.contains("hunter2"), "{kept}");
}

#[tokio::test]
async fn a_pull_on_a_peer_is_relayed() {
    let (own, theirs) = (Fake::new("docker", "1.44"), Fake::new("docker", "1.44"));
    let (peer, port) = serve_peer(search(&theirs)).await;
    let main = main_daemon(&own, &[(PEER, port)]);
    let mut fields = open(IMAGE);
    fields["daemon"] = json!(PEER);
    let _page = opened(listen(&main).await, fields.clone()).await;
    let started = format!("client start pull {IMAGE}");
    wait_until("it runs on the peer", || theirs.count(&started) == 1).await;
    assert_eq!(own.log(), "");
    let lines = lines_of(&peer, "console_launch");
    assert_eq!(lines[0]["relayed_by"], DAEMON_ID, "{lines:?}");
    assert_eq!(lines[0]["target"], IMAGE);
    assert_eq!(lines_of(&main, "console_launch"), Vec::<Value>::new());

    // A peer that is not there gets nothing, and the line is here.
    let main = main_daemon(&own, &[(PEER, closed_port().await)]);
    let mut page = page::console(listen(&main).await, fields).await;
    assert!(next(&mut page, "session-end", PATIENCE).await.is_some());
    let lines = lines_of(&main, "console_launch");
    assert_eq!(
        (&lines[0]["peer"], &lines[0]["target"]),
        (&json!(PEER), &json!(IMAGE))
    );
}
