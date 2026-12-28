//! The plan of a removal and the three verbs that remove, against an engine whose
//! objects can go.

use axum::http::StatusCode;
use ralphy_daemon::auth::{AuthPolicy, AuthState};
use ralphy_daemon::epoch::SessionEpoch;
use serde_json::{json, Value};

use crate::live::{wait_until, DOCKER};
use crate::lost::Lines;
use crate::operations::audit_lines;
use crate::peers::{main_daemon, peer, PEER};
use crate::{later, Daemon, Fake, DAEMON_ID};

const CONTAINER: &str = "engine.container.remove";
const PROJECT: &str = "engine.compose.remove";
const IMAGE: &str = "engine.image.remove";

fn id(letter: &str) -> String {
    letter.repeat(64)
}

/// The container `web` of the project `shop`: it has an anonymous volume, a named one, a
/// network and an image. Its stop takes `stop_ms`.
fn world(stop_ms: u64) -> Value {
    let shop = json!({ "com.docker.compose.project": "shop" });
    let volume = |name: &str, labels: &Value| {
        json!({
            "Name": name, "Driver": "local", "Mountpoint": "/m", "Scope": "local",
            "Labels": labels, "Options": null,
        })
    };
    let mounts = [id("a"), "shop_data".to_owned()];
    let mounts = mounts.map(|name| json!({ "Type": "volume", "Name": name }));
    let flags = json!({ "V1": { "Flags": 0, "Ports": [] } }).to_string();
    let labels = json!({ "com.microsoft.wsl.container.metadata": flags });
    json!({
        "containers": [{
            "Id": id("c"), "Names": ["/web"], "Image": "app:1", "ImageID": id("1"),
            "State": "running", "Status": "Up 2 hours", "Labels": shop, "Mounts": mounts,
            "NetworkSettings": { "Networks": { "shop": { "NetworkID": id("7") } } },
            "StopMs": stop_ms,
            "Inspect": {
                "Config": { "Labels": labels },
                "HostConfig": { "AutoRemove": false, "Binds": ["shop_data:/data"] },
            },
        }],
        "images": [{
            "Id": format!("sha256:{}", id("1")), "ParentId": "", "RepoTags": ["app:1"],
            "RepoDigests": [], "Created": 1, "Size": 100, "SharedSize": -1,
            "Containers": -1, "Labels": null,
        }],
        "volumes": [
            volume(&id("a"), &json!({ "com.docker.volume.anonymous": "" })),
            volume("shop_data", &shop),
        ],
        "networks": [{
            "Id": id("7"), "Name": "shop", "Driver": "bridge", "Labels": shop,
        }],
    })
}

fn engine(stop_ms: u64) -> Fake {
    let fake = Fake::new("docker", "1.44");
    let file = fake.log.path().join("world.json");
    std::fs::write(&file, world(stop_ms).to_string()).expect("the world is written");
    fake.with("--world", file.to_str().expect("a temp path is text"))
}

/// How many changes the engine got.
fn changes(engine: &Fake) -> usize {
    let log = engine.log();
    let is_change = |line: &&str| {
        let words = ["DELETE ", "POST ", "wslc "];
        words.iter().any(|word| line.starts_with(word))
    };
    log.lines().filter(is_change).count()
}

fn plan(daemon: &str, target: &str, id: &str) -> String {
    format!("/api/containers/removal?daemon={daemon}&engine={DOCKER}&target={target}&id={id}")
}

fn item(kind: &str, id: &str) -> Value {
    json!({ "kind": kind, "id": id })
}

fn image() -> Value {
    json!({ "kind": "image", "id": id("1"), "tags": ["app:1"] })
}

fn asked(target: &str, items: &[Value]) -> Value {
    json!({ "engine": DOCKER, "target": target, "items": items })
}

#[tokio::test]
async fn the_plan_of_a_removal_is_read_here_and_on_a_peer() {
    let (own, theirs) = (engine(0), engine(0));
    let (peer, port) = peer(&theirs).await;
    let main = main_daemon(&own, &[(PEER, port)]);
    let (status, reply) = main
        .get(&plan(DAEMON_ID, "container", &id("c")), None)
        .await;
    assert_eq!(status, StatusCode::OK, "{reply}");
    let here = reply["items"].clone();
    crate::golden::check("api-containers-removal", reply, &[]);

    let (status, reply) = main.get(&plan(PEER, "container", &id("c")), None).await;
    assert_eq!(status, StatusCode::OK, "{reply}");
    assert_eq!((&reply["daemon"], &reply["items"]), (&json!(PEER), &here));
    let (_, reply) = main.get(&plan(PEER, "project", "shop"), None).await;
    assert_eq!(reply["items"][1]["selected"], true, "{reply}");

    // One that is not there, and texts that no engine is asked about.
    let (_, reply) = main
        .get(&plan(DAEMON_ID, "container", &id("d")), None)
        .await;
    assert_eq!(reply["state"], "no-container", "{reply}");
    let (_, reply) = main.get(&plan(DAEMON_ID, "project", "shop2"), None).await;
    assert_eq!(reply["state"], "no-object", "{reply}");
    let before = own.log();
    for (target, id) in [("container", "web"), ("image", "app:1"), ("project", "")] {
        let (status, reply) = main.get(&plan(DAEMON_ID, target, id), None).await;
        assert_eq!(status, StatusCode::BAD_REQUEST, "{target}: {reply}");
    }
    assert_eq!(own.log(), before);
    assert_eq!(
        changes(&own) + changes(&theirs),
        0,
        "a plan changes nothing"
    );

    let route = plan(PEER, "container", &id("c"));
    let token = Some(crate::peers::TOKEN);
    let (status, _) = peer.get(&route, token).await;
    assert_eq!(status, StatusCode::FORBIDDEN, "a machine client");
}

#[tokio::test]
async fn a_removal_answers_what_is_gone_and_what_is_kept() {
    let fake = engine(0);
    let daemon = Daemon::of(&fake, AuthState::localhost());
    let items = [
        item("container", &id("c")),
        item("volume", &id("a")),
        item("volume", "other"),
        json!({ "kind": "image", "id": id("1"), "tags": ["app:2"] }),
    ];
    let (status, reply) = daemon
        .command(CONTAINER, asked(&id("c"), &items), None)
        .await;
    assert_eq!(status, StatusCode::OK, "{reply}");
    // `other` is not there: it is gone, and nobody asked the engine for it.
    assert_eq!(fake.asked("/volumes/other"), 0);
    crate::golden::check(CONTAINER, reply, &[]);

    let (_, reply) = daemon
        .command(IMAGE, asked(&id("1"), &[image()]), None)
        .await;
    crate::golden::check(IMAGE, reply, &[]);

    let fake = engine(0);
    let daemon = Daemon::of(&fake, AuthState::localhost());
    let items = [item("container", &id("c")), item("network", &id("7"))];
    let (_, reply) = daemon.command(PROJECT, asked("shop", &items), None).await;
    crate::golden::check(PROJECT, reply, &[]);
}

#[tokio::test]
async fn each_removal_writes_one_audit_line() {
    let fake = engine(0);
    let daemon = Daemon::of(&fake, AuthState::localhost());
    daemon.containers().await;
    let network = item("network", &id("7"));
    let web = item("container", &id("c"));
    let rows = [
        (PROJECT, asked("shop", &[network]), Some("shop")),
        (
            CONTAINER,
            asked(&id("c"), std::slice::from_ref(&web)),
            Some("web"),
        ),
        (IMAGE, asked(&id("1"), &[image()]), Some("app:1")),
        // It is refused, and the line names no target.
        (IMAGE, asked(&id("1"), &[web]), None),
    ];
    let named = rows.clone().map(|(verb, _, target)| (verb, target));
    for (verb, payload, _) in rows {
        daemon.command(verb, payload, None).await;
    }
    let lines = audit_lines(&daemon);
    let said = lines.iter().map(|line| {
        let verb = line["verb"].as_str().unwrap_or_default();
        (verb, line.get("target").and_then(Value::as_str))
    });
    assert_eq!(said.collect::<Vec<_>>(), named, "{lines:?}");
    assert_eq!(lines[0]["engine"], DOCKER);
}

#[tokio::test]
async fn only_an_operator_removes_and_only_in_the_shape() {
    let fake = engine(0);
    let token = "peer-token";
    let policy = AuthPolicy::Bearer(token.to_owned());
    let auth = AuthState::fixed(policy, SessionEpoch::in_memory_detached());
    let machine = Daemon::of(&fake, auth);
    let web = item("container", &id("c"));
    let good = asked(&id("c"), std::slice::from_ref(&web));
    let (_, reply) = machine.command(CONTAINER, good.clone(), Some(token)).await;
    assert_eq!(reply["failure"]["code"], "containers-operator-only");

    let daemon = Daemon::of(&fake, AuthState::localhost());
    let bad = [
        json!({ "engine": DOCKER, "target": id("c") }),
        json!({ "engine": DOCKER, "items": [web] }),
        asked("web", std::slice::from_ref(&web)),
        asked(&id("c"), &[web.clone(), web.clone()]),
        asked(&id("c"), &[]),
        asked(&id("d"), &[web]),
        asked(&id("c"), &[item("volume", "-f")]),
    ];
    for payload in bad {
        let (_, reply) = daemon.command(CONTAINER, payload.clone(), None).await;
        let code = &reply["failure"]["code"];
        assert_eq!(code, "containers-bad-target", "{payload}");
    }
    assert_eq!(fake.log(), "", "no engine is asked");
    let (_, reply) = daemon.command(CONTAINER, good, None).await;
    assert_eq!(reply["status"], "ok", "{reply}");
}

#[tokio::test]
async fn a_removal_goes_on_when_the_page_goes_away() {
    let fake = engine(500);
    let daemon = Daemon::of(&fake, AuthState::localhost());
    let items = [item("container", &id("c")), item("volume", &id("a"))];
    let stop = format!("POST /v1.44/containers/{}/stop", id("c"));
    tokio::select! {
        (_, reply) = daemon.command(CONTAINER, asked(&id("c"), &items), None) => {
            panic!("too early: {reply}")
        }
        () = wait_until("the removal began", || fake.count(&stop) == 1) => {}
    }
    let last = format!("wslc volume remove {}", id("a"));
    assert_eq!(fake.count(&last), 0);
    wait_until("the volume goes too", || fake.count(&last) == 1).await;
}

#[test]
fn a_removal_that_the_stop_of_the_daemon_cuts_says_what_is_not_known() {
    Lines::of_every_thread(tracing::Level::WARN, cut_removal);
}

async fn cut_removal(_lines: Lines) {
    let fake = engine(6_000);
    let daemon = Daemon::of(&fake, AuthState::localhost());
    let items = [item("container", &id("c")), item("volume", &id("a"))];
    let stop = format!("POST /v1.44/containers/{}/stop", id("c"));
    let ends = async {
        wait_until("the container stops", || fake.count(&stop) == 1).await;
        daemon.stop.send_replace(true);
        tokio::time::sleep(std::time::Duration::from_millis(100)).await;
        later(6).await;
    };
    let payload = asked(&id("c"), &items);
    let ((_, reply), ()) = tokio::join!(daemon.command(CONTAINER, payload.clone(), None), ends);
    let kept = json!([{ "kind": "volume", "id": id("a"), "why": "stopping" }]);
    let unknown = json!([item("container", &id("c"))]);
    let wanted = json!({ "status": "ok", "removed": [], "kept": kept, "unknown": unknown });
    assert_eq!(reply, wanted);

    let (_, reply) = daemon.command(CONTAINER, payload, None).await;
    let code = reply.pointer("/failure/code");
    let stops = json!("containers-daemon-stops");
    assert_eq!(code, Some(&stops), "nothing new begins");
}

#[tokio::test]
async fn a_removal_on_a_peer_is_relayed_and_audited_there() {
    let (own, theirs) = (engine(0), engine(0));
    let (peer, port) = peer(&theirs).await;
    let main = main_daemon(&own, &[(PEER, port)]);
    let mut payload = asked(&id("c"), &[item("container", &id("c"))]);
    payload["daemon"] = json!(PEER);
    let (_, reply) = main.command(CONTAINER, payload, None).await;
    assert_eq!(
        reply["removed"],
        json!([item("container", &id("c"))]),
        "{reply}"
    );
    assert_eq!(changes(&own), 0);
    assert_eq!(audit_lines(&main), Vec::<Value>::new());
    let lines = audit_lines(&peer);
    assert_eq!(lines.len(), 1, "{lines:?}");
    assert_eq!(lines[0]["relayed_by"], DAEMON_ID);
}
