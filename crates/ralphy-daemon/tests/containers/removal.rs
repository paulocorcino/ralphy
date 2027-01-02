//! The plan of a removal and the three verbs that remove, against an engine whose
//! objects can go.

use std::time::Duration;

use axum::http::StatusCode;
use ralphy_containers::{EngineKind, EngineSearch, Limits, Programs};
use ralphy_daemon::auth::{AuthPolicy, AuthState};
use ralphy_daemon::epoch::SessionEpoch;
use serde_json::{json, Value};

use crate::live::{wait_until, DOCKER};
use crate::lost::Lines;
use crate::operations::audit_lines;
use crate::peers::{main_daemon, peer, PEER};
use crate::{later, Daemon, Fake, DAEMON_ID};

mod apart;
mod owned;
mod unsure;

const CONTAINER: &str = "engine.container.remove";
const PROJECT: &str = "engine.compose.remove";
const IMAGE: &str = "engine.image.remove";

/// When each volume was made.
const MADE: &str = "2026-12-28T06:00:00Z";

fn id(letter: &str) -> String {
    letter.repeat(64)
}

/// The container `web` of the project `shop`: it has an anonymous volume, a named one, a
/// network and an image. Its stop takes `stop_ms`.
fn world(stop_ms: u64) -> Value {
    let shop = json!({ "com.docker.compose.project": "shop" });
    let made = |name: &str, labels: &Value| {
        json!({
            "Name": name, "Driver": "local", "Mountpoint": "/m", "Scope": "local",
            "CreatedAt": MADE,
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
            made(&id("a"), &json!({ "com.docker.volume.anonymous": "" })),
            made("shop_data", &shop),
        ],
        "networks": [{
            "Id": id("7"), "Name": "shop", "Driver": "bridge", "Labels": shop,
        }],
    })
}

fn engine(stop_ms: u64) -> Fake {
    in_world(Fake::new("docker", "1.44"), &world(stop_ms))
}

fn in_world(fake: Fake, world: &Value) -> Fake {
    let file = fake.log.path().join("world.json");
    std::fs::write(&file, world.to_string()).expect("the world is written");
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

fn volume(name: &str) -> Value {
    json!({ "kind": "volume", "id": name, "created": MADE })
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
        volume(&id("a")),
        volume("other"),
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
    let image_id = id("1");
    let shop = [
        item("network", &id("7")),
        volume("shop_data"),
        volume(&id("a")),
    ];
    let web = item("container", &id("c"));
    let rows = [
        (PROJECT, asked("shop", &shop), Some("shop")),
        (
            CONTAINER,
            asked(&id("c"), &[web.clone(), image()]),
            Some("web"),
        ),
        // The page says which tags the image has, so they are beside its ID.
        (IMAGE, asked(&id("1"), &[image()]), Some(image_id.as_str())),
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
    let counts = |line: &Value| {
        let kinds = ["container", "network", "volume", "image"];
        kinds.map(|kind| line["items"][kind].as_u64())
    };
    let every: Vec<_> = lines.iter().map(counts).collect();
    let of = |counts: [u64; 4]| counts.map(Some);
    let wanted = [
        of([0, 1, 2, 0]),
        of([1, 0, 0, 1]),
        of([0, 0, 0, 1]),
        [None; 4],
    ];
    assert_eq!(every, wanted);
    assert_eq!(lines[0]["volumes"], json!(["shop_data", id("a")]));
    assert_eq!(lines[2]["tags"], json!(["app:1"]));
    assert_eq!(lines[0].get("tags"), None);
    // The page gave this one no other name, so its ID is there.
    assert_eq!(lines[1]["images"], json!([id("1")]));
    assert_eq!(lines[2].get("images"), None, "it is the target");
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
    let items = [item("container", &id("c")), volume(&id("a"))];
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

/// A daemon whose engine has the limits `limits`.
fn limited(engine: &Fake, limits: &Limits) -> Daemon {
    let programs = Programs::default().with(EngineKind::WslContainers, engine.command());
    let search = EngineSearch::of([engine.place()], Daemon::patient(limits));
    Daemon::searching(search.with_programs(programs), AuthState::localhost())
}

#[tokio::test]
async fn one_removal_at_a_time_runs_on_an_engine() {
    let fake = engine(1_000);
    let daemon = Daemon::of(&fake, AuthState::localhost());
    let stop = format!("POST /v1.44/containers/{}/stop", id("c"));
    let first = asked(&id("c"), &[item("container", &id("c"))]);
    let second = asked("shop", &[volume("shop_data")]);
    let then = async {
        wait_until("the first one stops it", || fake.count(&stop) == 1).await;
        let (_, two) = daemon.command(PROJECT, second.clone(), None).await;
        let row = daemon.containers().await["daemons"][0]["engines"][0].clone();
        // The refusal came while the first one still ran.
        assert_eq!(row["removing"]["target"], "container", "{row}");
        two
    };
    let ((_, one), two) = tokio::join!(daemon.command(CONTAINER, first, None), then);
    let gone = json!([item("container", &id("c"))]);
    assert_eq!(one["removed"], gone, "{one}");
    let code = &two["failure"]["code"];
    assert_eq!(code, "containers-removal-runs", "{two}");

    // Its end lets the next one begin, and its reply has what it left.
    let row = daemon.containers().await["daemons"][0]["engines"][0].clone();
    assert_eq!((row.get("removing"), row.get("removed")), (None, None));
    let (_, two) = daemon.command(PROJECT, second, None).await;
    assert_eq!(
        two["removed"],
        json!([item("volume", "shop_data")]),
        "{two}"
    );
}

#[tokio::test]
async fn a_removal_that_could_not_read_first_says_that_nothing_was_sent() {
    let fake = engine(0).with("--silent-at", "/volumes=1");
    let limits = Limits {
        call: Duration::from_secs(1),
        ..Limits::default()
    };
    let daemon = limited(&fake, &limits);
    let items = [item("container", &id("c")), volume("shop_data")];
    let (_, reply) = daemon
        .command(CONTAINER, asked(&id("c"), &items), None)
        .await;
    let code = &reply["failure"]["code"];
    assert_eq!(code, "containers-nothing-sent", "{reply}");
    assert_eq!(changes(&fake), 0);
}

#[test]
fn a_removal_that_the_stop_of_the_daemon_cuts_says_what_is_not_known() {
    Lines::of_every_thread(tracing::Level::WARN, cut_removal);
}

async fn cut_removal(_lines: Lines) {
    let fake = engine(6_000);
    let daemon = Daemon::of(&fake, AuthState::localhost());
    let items = [item("container", &id("c")), volume(&id("a"))];
    let stop = format!("POST /v1.44/containers/{}/stop", id("c"));
    let ends = async {
        wait_until("the container stops", || fake.count(&stop) == 1).await;
        daemon.stop.send_replace(true);
        tokio::time::sleep(Duration::from_millis(100)).await;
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

#[test]
fn a_volume_that_went_too_is_in_the_reply_and_in_the_log() {
    // Another program removes the volume right after the last look at it, and Podman takes
    // the one whose name starts with it.
    let mut world = world(0);
    let mut longer = world["volumes"][1].clone();
    longer["Name"] = json!("shop_data_backup");
    world["volumes"][1]["GoneAfterLists"] = json!(3);
    world["volumes"][0] = longer;
    world["containers"] = json!([]);
    Lines::of_every_thread(tracing::Level::WARN, |lines| went_too(lines, world));
}

async fn went_too(lines: Lines, world: Value) {
    let fake = in_world(Fake::new("podman", "1.40"), &world);
    let daemon = Daemon::of(&fake, AuthState::localhost());
    let list = daemon.containers().await;
    let engine = list.pointer("/daemons/0/engines/0/id").expect("an ID");
    let remove = async |name: &str| {
        let payload = json!({ "engine": engine, "target": "shop", "items": [volume(name)] });
        daemon.command(PROJECT, payload, None).await.1
    };
    let reply = remove("shop_data").await;
    assert_eq!(
        reply.get("gone_too"),
        Some(&json!(["shop_data_backup"])),
        "{reply}"
    );
    crate::golden::check("engine.compose.remove--gone-too", reply, &[]);
    let said = |line: &&str| line.contains("gone too");
    let log = lines.text();
    let line = log.lines().find(said).expect("a warning");
    let id = engine.as_str().expect("text");
    for part in ["WARN", id, "shop_data_backup"] {
        assert!(line.contains(part), "{part}: {line}");
    }

    // The control: nothing went with this one.
    let reply = remove("other").await;
    assert_eq!(reply.get("gone_too"), None, "{reply}");
    assert_eq!(lines.text().lines().filter(said).count(), 1);
}
