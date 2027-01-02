//! A removal that the daemon runs with no page that waits: its number, what each read of
//! the engines says of it, its cancel, and what it left.

use super::*;

const CONTAINERS: &str = "engine.containers.remove";
const CANCEL: &str = "engine.removal.cancel";
const CLOSE: &str = "engine.removal.close";

/// The engine in a new read of the page.
async fn row(daemon: &Daemon) -> Value {
    let listed = daemon.containers().await;
    listed
        .pointer("/daemons/0/engines/0")
        .cloned()
        .unwrap_or_default()
}

/// The engine, once no removal runs on it.
async fn ended(daemon: &Daemon) -> Value {
    loop {
        let row = row(daemon).await;
        if row.get("removing").is_none() {
            return row;
        }
        tokio::time::sleep(Duration::from_millis(20)).await;
    }
}

async fn begin(daemon: &Daemon, target: &str, items: &[Value]) -> Value {
    let (_, reply) = daemon.command(CONTAINERS, asked(target, items), None).await;
    assert!(reply.get("started").is_some(), "{reply}");
    reply
}

async fn tell(daemon: &Daemon, verb: &str, number: &Value) -> Value {
    let payload = json!({ "engine": DOCKER, "number": number });
    daemon.command(verb, payload, None).await.1
}

/// A second container beside `web`, with its stop of `stop_ms`.
fn two(stop_ms: u64) -> Value {
    let world = world(stop_ms);
    let web = world.pointer("/containers/0").cloned().unwrap_or_default();
    let named = [("Id", json!(id("d"))), ("Names", json!(["/other"]))];
    let other = with(web.clone(), named);
    with(world, [("containers", json!([web, other]))])
}

fn with<const N: usize>(mut value: Value, fields: [(&str, Value); N]) -> Value {
    let fields = fields.map(|(name, field)| (name.to_owned(), field));
    let own = value.as_object_mut().expect("the value is an object");
    own.extend(fields);
    value
}

#[tokio::test]
async fn a_removal_shows_while_it_runs_and_what_it_left_until_it_is_closed() {
    let fake = engine(500);
    let daemon = Daemon::of(&fake, AuthState::localhost());
    let items = [
        item("container", &id("c")),
        json!({ "kind": "volume", "id": "shop_data", "created": "2026-01-01T00:00:00Z" }),
    ];
    let reply = begin(&daemon, &id("c"), &items).await;
    let number = reply["started"].clone();
    crate::golden::check(CONTAINERS, reply, &["/started"]);
    let stop = format!("POST /v1.44/containers/{}/stop", id("c"));
    wait_until("the container stops", || fake.count(&stop) == 1).await;

    let now = row(&daemon).await;
    assert_eq!(now["removes"], json!(["containers"]));
    assert_eq!(now["removing"]["number"], number);
    crate::golden::check(
        "api-containers--removing",
        now["removing"].clone(),
        &["/number"],
    );

    let after = ended(&daemon).await;
    assert_eq!(after["removed"]["number"], number, "{after}");
    crate::golden::check(
        "api-containers--removed",
        after["removed"].clone(),
        &["/number"],
    );

    // A removal whose verb answers at the end hides none of it.
    let (_, reply) = daemon
        .command(PROJECT, asked("shop", &[item("network", &id("7"))]), None)
        .await;
    assert_eq!(reply["removed"], json!([item("network", &id("7"))]));

    // A page that closes an older one closes nothing.
    let older = json!("01ARZ3NDEKTSV4RRFFQ69G5FAV");
    assert_eq!(tell(&daemon, CLOSE, &older).await["status"], "ok");
    assert_eq!(row(&daemon).await["removed"]["number"], number);
    crate::golden::check(CLOSE, tell(&daemon, CLOSE, &number).await, &[]);
    assert_eq!(row(&daemon).await.get("removed"), None);
}

#[tokio::test]
async fn a_removal_on_a_peer_shows_here_and_to_no_machine_client() {
    let (own, theirs) = (engine(0), engine(1_000));
    let (peer, port) = peer(&theirs).await;
    let main = main_daemon(&own, &[(PEER, port)]);
    let mut payload = asked(&id("c"), &[item("container", &id("c")), volume(&id("a"))]);
    payload["daemon"] = json!(PEER);
    let (_, reply) = main.command(CONTAINERS, payload, None).await;
    let number = &reply["started"];
    let on_peer = async || main.containers().await["daemons"][1]["engines"][0].clone();
    let as_machine = async || {
        let token = Some(crate::peers::TOKEN);
        let (_, reply) = peer.get("/api/containers?local=1", token).await;
        let row = reply["daemons"][0]["engines"][0].clone();
        assert_eq!(row["state"], "ready", "{reply}");
        (row.get("removing").cloned(), row.get("removed").cloned())
    };
    assert_eq!(&on_peer().await["removing"]["number"], number, "{reply}");
    assert_eq!(as_machine().await, (None, None));

    let cancel = json!({ "daemon": PEER, "engine": DOCKER, "number": number });
    main.command(CANCEL, cancel, None).await;
    let row = loop {
        let row = on_peer().await;
        if row.get("removing").is_none() {
            break row;
        }
        tokio::time::sleep(Duration::from_millis(50)).await;
    };
    assert_eq!(row["removed"]["kept"][0]["why"], "cancelled", "{row}");
    assert_eq!(as_machine().await, (None, None));
}

#[tokio::test]
async fn a_cancel_ends_what_began_and_keeps_the_rest() {
    let fake = engine(500);
    let daemon = Daemon::of(&fake, AuthState::localhost());
    let items = [item("container", &id("c")), volume(&id("a"))];
    let reply = begin(&daemon, &id("c"), &items).await;
    let stop = format!("POST /v1.44/containers/{}/stop", id("c"));
    wait_until("the container stops", || fake.count(&stop) == 1).await;
    let cancelled = tell(&daemon, CANCEL, &reply["started"]).await;
    crate::golden::check(CANCEL, cancelled, &[]);
    assert_eq!(row(&daemon).await["removing"]["cancelled"], true);

    let removed = ended(&daemon).await["removed"].clone();
    assert_eq!(removed["removed"], json!([item("container", &id("c"))]));
    let kept = json!([{ "kind": "volume", "id": id("a"), "why": "cancelled" }]);
    assert_eq!(removed["kept"], kept, "{removed}");
}

#[tokio::test]
async fn a_removal_of_several_has_no_limit_for_the_whole() {
    let limits = Limits {
        longest_operation: Duration::from_millis(4_000),
        after_stop: Duration::from_millis(1_000),
        ..Limits::default()
    };
    // The one that shares the network of the other goes first, so their stops add up.
    let mut world = two(2_500);
    let needs = json!(format!("container:{}", id("c")));
    world["containers"][1]["Inspect"]["HostConfig"]["NetworkMode"] = needs;
    let fake = in_world(Fake::new("docker", "1.44"), &world);
    let daemon = limited(&fake, &limits);
    let both = ["c", "d"].map(|letter| item("container", &id(letter)));
    let target = format!("{},{}", id("c"), id("d"));
    begin(&daemon, &target, &both).await;
    let removed = ended(&daemon).await["removed"].clone();
    assert_eq!(removed["removed"], json!(both), "{removed}");
}

#[tokio::test]
async fn a_removal_that_could_not_read_keeps_everything() {
    let fake = engine(0).with("--silent-at", "/volumes=1");
    let limits = Limits {
        call: Duration::from_secs(1),
        ..Limits::default()
    };
    let daemon = limited(&fake, &limits);
    daemon.containers().await;
    let items = [item("container", &id("c")), volume("shop_data")];
    begin(&daemon, &id("c"), &items).await;
    let removed = ended(&daemon).await["removed"].clone();
    let kept = json!([
        { "kind": "container", "id": id("c"), "why": "not-read" },
        { "kind": "volume", "id": "shop_data", "why": "not-read" },
    ]);
    assert_eq!(removed["kept"], kept, "{removed}");
    assert_eq!(removed["items"][0]["name"], "web", "{removed}");
    assert_eq!(changes(&fake), 0);
}

#[tokio::test]
async fn a_removal_of_several_takes_at_most_a_hundred_each_once() {
    let fake = engine(0);
    let daemon = Daemon::of(&fake, AuthState::localhost());
    let ids: Vec<String> = (0..101).map(|n| format!("{n:064x}")).collect();
    let web = [item("container", &id("c"))];
    let bad = [
        ids.join(","),
        format!("{0},{0}", id("c")),
        format!("{},web", id("c")),
        format!("{},", id("c")),
        id("d"),
    ];
    for target in bad {
        let (_, reply) = daemon.command(CONTAINERS, asked(&target, &web), None).await;
        let code = &reply["failure"]["code"];
        assert_eq!(code, "containers-bad-target", "{target}");
        if target != id("d") {
            let (status, _) = daemon
                .get(&plan(DAEMON_ID, "containers", &target), None)
                .await;
            assert_eq!(status, StatusCode::BAD_REQUEST, "{target}");
        }
    }
    let (_, reply) = daemon
        .get(&plan(DAEMON_ID, "containers", &ids[..100].join(",")), None)
        .await;
    assert_eq!(reply["state"], "no-container", "{reply}");
}

#[tokio::test]
async fn the_audit_line_names_each_container_and_network() {
    let fake = in_world(Fake::new("docker", "1.44"), &two(0));
    let daemon = Daemon::of(&fake, AuthState::localhost());
    daemon.containers().await;
    let both = ["c", "d"].map(|letter| item("container", &id(letter)));
    let target = format!("{},{}", id("c"), id("d"));
    let items = [both[0].clone(), both[1].clone(), item("network", &id("7"))];
    let number = begin(&daemon, &target, &items).await["started"].clone();
    tell(&daemon, CANCEL, &number).await;
    let lines = audit_lines(&daemon);
    assert_eq!(lines[0]["target"], "2 containers");
    assert_eq!(lines[0]["containers"], json!(["web", "other"]));
    assert_eq!(lines[0]["networks"], json!([id("7")]));
    assert_eq!(
        (&lines[1]["verb"], &lines[1]["target"]),
        (&json!(CANCEL), &number)
    );
}
