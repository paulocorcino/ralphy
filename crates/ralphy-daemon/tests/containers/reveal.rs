//! The verb that shows the values of a container: who may ask, and where the values
//! may be. Every value of the fixture that may not be shown has the word "forbidden".

use ralphy_containers::Limits;
use ralphy_daemon::auth::AuthState;
use serde_json::{json, Value};

use crate::detail::database;
use crate::live::{wait_until, DOCKER, PATIENCE};
use crate::lost::Lines;
use crate::operations::audit_lines;
use crate::peers::{main_daemon, peer, PEER, TOKEN};
use crate::relayed::{ask, browser, on, DEVICE};
use crate::said::stored;
use crate::{Daemon, Fake, DAEMON_ID};

const REVEAL: &str = "engine.container.reveal";
const PAGE: &str = "/api/command";
const RELAY: &str = "/api/peer/command";
const MARKER: &str = "forbidden";

fn own() -> (&'static str, Value) {
    (REVEAL, json!({ "engine": DOCKER, "id": database() }))
}

fn code(reply: &Value) -> Option<&str> {
    reply.pointer("/failure/code").and_then(Value::as_str)
}

/// How often the values were read.
fn read(engine: &Fake) -> usize {
    engine.asked(&format!("/containers/{}/json", database()))
}

#[test]
fn a_reveal_is_audited_without_a_value() {
    Lines::of_every_thread(tracing::Level::TRACE, async |lines| {
        let engine = Fake::new("origin", "1.44");
        let daemon = Daemon::new([engine.place()], AuthState::localhost());
        let reply = ask(&daemon, PAGE, own(), &[]).await;
        let values = &reply["values"]["environment"][0]["value"];
        assert_eq!(values, "postgres://sa:forbidden=env@db/shop", "{reply}");
        crate::golden::check(REVEAL, reply, &[]);
        let audit = audit_lines(&daemon);
        assert_eq!(audit.len(), 1, "one line for the reveal: {audit:?}");
        let line = &audit[0];
        let named = ["verb", "engine", "target"].map(|name| line[name].clone());
        assert_eq!(named, [REVEAL, DOCKER, &database()].map(|text| json!(text)));

        // An answer that does not read has values too. The line is there before it.
        let id = database();
        let bad =
            Fake::new("origin", "1.44").with("--status", &format!("/containers/{id}/json=200"));
        let bad = bad.with("--says", r#"{"Config":{"Env":["A=forbidden"]},"Args":7}"#);
        let broken = Daemon::new([bad.place()], AuthState::localhost());
        let reply = ask(&broken, PAGE, own(), &[]).await;
        assert_eq!(
            code(&reply),
            Some("containers-engine-not-reachable"),
            "{reply}"
        );
        assert!(!reply.to_string().contains(MARKER), "{reply}");
        assert_eq!(audit_lines(&broken).len(), 1);

        let path = format!("/containers/{id}/json=1");
        let silent = Fake::new("origin", "1.44").with("--silent-at", &path);
        let limits = Limits {
            // The call may not end while the test waits, or a late line would do.
            call: PATIENCE * 10,
            ..Limits::default()
        };
        let waits = Daemon::with_limits([silent.place()], AuthState::localhost(), &limits);
        let has_line = || read(&silent) == 1 && audit_lines(&waits).len() == 1;
        let asks = ask(&waits, PAGE, own(), &[]);
        let waited = wait_until("the line is there before the values", has_line);
        let first = futures_util::future::select(Box::pin(asks), Box::pin(waited)).await;
        let is_line = matches!(first, futures_util::future::Either::Right(_));
        assert!(is_line, "the engine is silent, so there is no reply");

        let log = lines.text();
        assert!(log.contains("looked for a container engine"), "{log}");
        let (kept, also) = (stored(daemon.store.path()), stored(broken.store.path()));
        for text in [log, kept, also] {
            assert!(!text.contains(MARKER), "{text}");
        }
    });
}

#[tokio::test]
async fn a_reveal_is_refused_on_a_plain_connection() {
    let engine = Fake::new("origin", "1.44");
    let daemon = Daemon::new([engine.place()], AuthState::localhost());
    let plain = [("x-forwarded-for", "192.0.2.7")];
    let reply = ask(&daemon, PAGE, own(), &plain).await;
    assert_eq!(code(&reply), Some("vault-secret-in-clear"), "{reply}");
    assert_eq!(engine.log(), "", "no engine is asked");
    let line = audit_lines(&daemon).pop().expect("a refusal has a line");
    assert_eq!(line.get("target"), None, "nothing was shown: {line}");

    let stop = ("engine.container.stop", own().1);
    let reply = ask(&daemon, PAGE, stop, &plain).await;
    assert_eq!(reply["status"], "ok", "a stop shows no secret: {reply}");
    let https = [plain[0], ("x-forwarded-proto", "https")];
    let reply = ask(&daemon, PAGE, own(), &https).await;
    assert_eq!(reply["status"], "ok", "{reply}");
}

#[tokio::test]
async fn a_peer_reveals_only_for_a_page() {
    let engine = Fake::new("origin", "1.44");
    let (peer, _) = peer(&engine).await;
    let bearer = format!("Bearer {TOKEN}");
    let bearer = ("authorization", bearer.as_str());
    let page = ("x-ralphy-relayed-device", DEVICE);
    let plain = ("x-forwarded-for", "192.0.2.7");
    let refused = [
        (RELAY, vec![bearer], "containers-operator-only"),
        (PAGE, vec![bearer, page], "containers-operator-only"),
        (RELAY, vec![bearer, page, plain], "vault-secret-in-clear"),
    ];
    for (path, headers, wanted) in refused {
        let reply = ask(&peer, path, own(), &headers).await;
        assert_eq!(code(&reply), Some(wanted), "{path} {headers:?}: {reply}");
    }
    assert_eq!(engine.log(), "", "no engine is asked");
    let reply = ask(&peer, RELAY, own(), &[bearer, page]).await;
    assert_eq!(reply["status"], "ok", "{reply}");
    assert!(reply.to_string().contains(MARKER), "{reply}");
}

#[test]
fn the_values_of_a_peer_are_only_in_the_reply() {
    Lines::of_every_thread(tracing::Level::TRACE, async |lines| {
        let (own, theirs) = (Fake::new("docker", "1.44"), Fake::new("origin", "1.44"));
        let (peer, port) = peer(&theirs).await;
        let main = main_daemon(&own, &[(PEER, port)]);
        let (cookie, device) = browser(&main).await;
        let cookie = ("cookie", cookie.as_str());

        let plain = [cookie, ("x-forwarded-for", "192.0.2.7")];
        let reply = ask(&main, PAGE, (REVEAL, on(PEER)), &plain).await;
        assert_eq!(code(&reply), Some("vault-secret-in-clear"), "{reply}");
        assert_eq!(audit_lines(&peer), [json!(null); 0], "it is not relayed");
        assert_eq!(audit_lines(&main).len(), 1, "the refusal is here");

        let reply = ask(&main, PAGE, (REVEAL, on(PEER)), &[cookie]).await;
        assert!(reply["values"].to_string().contains(MARKER), "{reply}");
        assert_eq!(read(&theirs), 1, "it is read once");
        let audit = audit_lines(&peer);
        assert_eq!(audit.len(), 1, "one line on the peer: {audit:?}");
        let line = &audit[0];
        let named = ["verb", "device", "relayed_by"].map(|name| line[name].clone());
        assert_eq!(named, [REVEAL, &device, DAEMON_ID].map(|text| json!(text)));
        assert_eq!(audit_lines(&main).len(), 1, "and no second one here");

        let log = lines.text();
        assert!(log.contains("looked for a container engine"), "{log}");
        for text in [log, stored(main.store.path()), stored(peer.store.path())] {
            assert!(!text.contains(MARKER), "{text}");
        }
    });
}
