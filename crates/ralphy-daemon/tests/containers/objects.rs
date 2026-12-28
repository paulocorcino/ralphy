//! The images, the volumes and the networks of the routes, and the verb that measures
//! the volume sizes.

use std::path::Path;

use axum::http::StatusCode;
use ralphy_daemon::auth::{AuthPolicy, AuthState};
use ralphy_daemon::epoch::SessionEpoch;
use ralphy_daemon::registry::{save_to, RegistryStore};
use serde_json::{json, Value};

use crate::live::DOCKER;
use crate::operations::{audit_lines, lines_of};
use crate::peers::{main_daemon, peer, PEER};
use crate::{Daemon, Fake, DAEMON_ID};

const SIZE: &str = "engine.volume.size";
const KINDS: [&str; 3] = ["images", "volumes", "networks"];

fn engine() -> Fake {
    Fake::new("objects", "1.44")
}

fn of(letter: &str) -> String {
    letter.repeat(64)
}

/// The route of one object of the kind `what` of the daemon `daemon`.
fn detail(daemon: &str, what: &str, id: &str) -> String {
    format!("/api/containers/detail?kind={what}&daemon={daemon}&engine={DOCKER}&id={id}")
}

/// The path of the list of each kind, as the engine is asked for it.
fn asked_of(what: &str) -> &'static str {
    match what {
        "images" => "/images/json",
        "volumes" => "/volumes",
        _ => "/networks",
    }
}

#[tokio::test]
async fn each_kind_is_joined_with_the_peers() {
    let (own, theirs) = (engine(), engine());
    let (_peer, port) = peer(&theirs).await;
    let main = main_daemon(&own, &[(PEER, port)]);
    for what in KINDS {
        let route = format!("/api/containers?kind={what}");
        let (status, reply) = main.get(&route, None).await;
        assert_eq!(status, StatusCode::OK, "{reply}");
        for (at, daemon) in [(0, DAEMON_ID), (1, PEER)] {
            let row = &reply["daemons"][at];
            assert_eq!(row["daemon"], daemon, "{reply}");
            let listed = row["engines"][0][what].as_array();
            assert!(listed.is_some_and(|list| !list.is_empty()), "{reply}");
        }
        assert_eq!(theirs.asked(asked_of(what)), 1, "{}", theirs.log());
        crate::golden::check(&format!("api-containers--{what}"), reply, &[]);
    }
}

#[tokio::test]
async fn the_counts_are_a_read_of_their_own() {
    let (own, theirs) = (engine(), engine());
    let (_peer, port) = peer(&theirs).await;
    let main = main_daemon(&own, &[(PEER, port)]);

    // No kind is the containers, which ask an engine for no other list.
    let reply = main.containers().await;
    for at in [0, 1] {
        let row = &reply["daemons"][at]["engines"][0];
        assert_ne!(row["containers"], json!([]), "{reply}");
        assert_eq!(row.get("counts"), None, "{reply}");
    }
    for fake in [&own, &theirs] {
        for what in KINDS {
            assert_eq!(fake.asked(asked_of(what)), 0, "{}", fake.log());
        }
    }
    crate::golden::check("api-containers--objects", reply, &[]);

    let (status, reply) = main.get("/api/containers?kind=counts", None).await;
    assert_eq!(status, StatusCode::OK, "{reply}");
    let counts = json!({ "images": 5, "volumes": 3, "networks": 3 });
    for (at, daemon) in [(0, DAEMON_ID), (1, PEER)] {
        let row = &reply["daemons"][at];
        assert_eq!(row["daemon"], daemon, "{reply}");
        assert_eq!(row["engines"][0]["counts"], counts, "{reply}");
    }
    crate::golden::check("api-containers--counts", reply, &[]);
}

#[tokio::test]
async fn an_object_is_read_here_and_on_a_peer() {
    let (own, theirs) = (engine(), engine());
    let (_peer, port) = peer(&theirs).await;
    let main = main_daemon(&own, &[(PEER, port)]);
    let rows = [
        ("images", of("2"), "image"),
        ("volumes", "kc-data".to_owned(), "volume"),
        ("networks", of("7"), "network"),
    ];
    for (what, id, field) in rows {
        let (status, mut reply) = main.get(&detail(DAEMON_ID, what, &id), None).await;
        assert_eq!(status, StatusCode::OK, "{reply}");
        assert_eq!(reply["state"], "ready", "{reply}");
        assert!(reply[field].is_object(), "{reply}");
        let name = format!("api-containers-detail--{field}");
        crate::golden::check(&name, reply.clone(), &[]);
        let (status, relayed) = main.get(&detail(PEER, what, &id), None).await;
        assert_eq!(status, StatusCode::OK, "{relayed}");
        reply["daemon"] = json!(PEER);
        assert_eq!(relayed, reply);
    }
    let gone = detail(DAEMON_ID, "volumes", "no_such_volume");
    let (_, reply) = main.get(&gone, None).await;
    assert_eq!(reply["state"], "no-object", "{reply}");
    // The name of a volume is not the ID of an image.
    let (status, reply) = main
        .get(&detail(DAEMON_ID, "images", "kc-data"), None)
        .await;
    assert_eq!(status, StatusCode::BAD_REQUEST, "{reply}");
}

#[tokio::test]
async fn an_object_of_a_project_names_its_files() {
    let temp = tempfile::tempdir().expect("this test needs a temp dir");
    let fixtures = tempfile::tempdir().expect("this test needs a temp dir");
    let shop = temp.path().join("shop");
    let written = |file: &Path| {
        let folder = file.parent().expect("the file is in a folder");
        std::fs::create_dir_all(folder).expect("a folder is made");
        std::fs::write(file, "services:\n").expect("a file is written");
    };
    written(&shop.join("compose.yaml"));
    written(&shop.join("api/Dockerfile"));
    copy_with_project(fixtures.path(), &shop);
    let theirs = Fake::new(fixtures.path().to_str().expect("a temp path"), "1.44");
    let daemon = Daemon::new([theirs.place()], AuthState::localhost());
    let mut projects = RegistryStore::default();
    projects.upsert("acme/shop", &shop.to_string_lossy());
    let file = daemon.store.path().join("repos.toml");
    save_to(&projects, &file).expect("the project is stored");

    let compose = json!({ "repo": "acme/shop", "path": "compose.yaml" });
    for (what, id) in [("volumes", "shop_data".to_owned()), ("networks", of("7"))] {
        let (_, reply) = daemon.get(&detail(DAEMON_ID, what, &id), None).await;
        assert_eq!(reply["compose_file"], compose, "{reply}");
    }
    let (_, reply) = daemon
        .get(&detail(DAEMON_ID, "images", &of("2")), None)
        .await;
    let dockerfile = json!({ "repo": "acme/shop", "path": "api/Dockerfile" });
    assert_eq!(reply["dockerfile"], dockerfile, "{reply}");
    assert_eq!(reply["image"]["rebuilt"], Value::Null, "the real one");
    assert_ne!(reply["image"]["layers"], json!([]), "{reply}");
}

/// The fixtures `objects` in `copy`, whose compose project is in the folder `shop`.
fn copy_with_project(copy: &Path, shop: &Path) {
    let fixtures = Path::new(env!("CARGO_MANIFEST_DIR"));
    let fixtures = fixtures.join("../ralphy-containers/tests/fixtures/objects");
    let folder = json!(shop).to_string();
    let folder = folder.trim_matches('"');
    for one in std::fs::read_dir(fixtures).expect("the fixture reads") {
        let one = one.expect("the fixture reads");
        let text = std::fs::read_to_string(one.path()).expect("the fixture reads");
        let text = text.replace("/srv/shop", folder);
        std::fs::write(copy.join(one.file_name()), text).expect("it is copied");
    }
}

#[tokio::test]
async fn measuring_volume_sizes_is_audited_once() {
    let fake = engine();
    let daemon = Daemon::new([fake.place()], AuthState::localhost());
    let (_, listed) = daemon.get("/api/containers?kind=volumes", None).await;
    let volumes = &listed["daemons"][0]["engines"][0]["volumes"];
    assert_eq!(volumes[0]["size"], Value::Null, "{listed}");
    assert_eq!(audit_lines(&daemon), Vec::<Value>::new(), "a read");
    assert_eq!(fake.asked("/system/df"), 0);

    let target = json!({ "engine": DOCKER });
    let (status, reply) = daemon.command(SIZE, target, None).await;
    assert_eq!(status, StatusCode::OK, "{reply}");
    crate::golden::check(SIZE, reply, &[]);
    assert_eq!(fake.asked("/system/df"), 1);
    let lines = audit_lines(&daemon);
    assert_eq!(lines.len(), 1, "{lines:?}");
    let line = &lines[0];
    let said = [&line["verb"], &line["engine"], &line["target"]];
    assert_eq!(said, [SIZE, DOCKER, "volumes"], "{line}");
}

#[tokio::test]
async fn volume_sizes_of_a_peer_are_audited_on_that_peer() {
    let (own, theirs) = (engine(), engine());
    let (peer, port) = peer(&theirs).await;
    let main = main_daemon(&own, &[(PEER, port)]);
    let target = json!({ "daemon": PEER, "engine": DOCKER });
    let (_, reply) = main.command(SIZE, target, None).await;
    assert_eq!(reply["sizes"][0]["size"], 1_400_000_000_i64, "{reply}");
    assert_eq!(
        (own.asked("/system/df"), theirs.asked("/system/df")),
        (0, 1)
    );
    assert_eq!(audit_lines(&main), Vec::<Value>::new());
    assert_eq!(lines_of(&peer, "command").len(), 1);
}

#[tokio::test]
async fn a_bearer_measures_no_volume() {
    let fake = engine();
    let policy = AuthPolicy::Bearer("machine-token".to_owned());
    let auth = AuthState::fixed(policy, SessionEpoch::in_memory_detached());
    let daemon = Daemon::new([fake.place()], auth);
    let target = json!({ "engine": DOCKER });
    let (_, reply) = daemon.command(SIZE, target, Some("machine-token")).await;
    assert_eq!(
        reply["failure"]["code"], "containers-operator-only",
        "{reply}"
    );
    assert_eq!(fake.log(), "", "no engine was called");
}
