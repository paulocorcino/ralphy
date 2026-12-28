//! What the origin route answers for one container, and the files of its labels.

use std::path::Path;

use axum::http::StatusCode;
use ralphy_daemon::auth::AuthState;
use ralphy_daemon::registry::{save_to, RegistryStore};
use serde_json::{json, Value};

use crate::detail::database;
use crate::live::DOCKER;
use crate::lost::Lines;
use crate::peers::{main_daemon, peer, PEER};
use crate::{Daemon, Fake, DAEMON_ID};

const REPO: &str = "acme/shop";
const LABELS: &str = "/Config/Labels/com.docker.compose.project";

fn path(daemon: &str) -> String {
    let id = database();
    format!("/api/containers/origin?daemon={daemon}&engine={DOCKER}&id={id}")
}

fn write(file: &Path) {
    let folder = file.parent().expect("the file is in a folder");
    std::fs::create_dir_all(folder).expect("a folder is made");
    std::fs::write(file, "services:\n").expect("a file is written");
}

/// The engine of the fixture `origin`, whose container names the compose file `file` and
/// the folder `folder` in its labels.
fn engine(copy: &Path, file: &Path, folder: &Path) -> Fake {
    let fixture = Path::new(env!("CARGO_MANIFEST_DIR"));
    let fixture = fixture.join("../ralphy-containers/tests/fixtures/origin");
    let inspected = format!("containers_{}_json.json", database());
    for one in std::fs::read_dir(fixture).expect("the fixture reads") {
        let one = one.expect("the fixture reads");
        let text = std::fs::read_to_string(one.path()).expect("the fixture reads");
        let text = if one.file_name().to_str() == Some(&inspected) {
            let mut value: Value = serde_json::from_str(&text).expect("the fixture is JSON");
            let labels = [("config_files", file), ("working_dir", folder)];
            for (name, path) in labels {
                let label = value.pointer_mut(&format!("{LABELS}.{name}"));
                *label.expect("the fixture has the label") = json!(path);
            }
            value.to_string()
        } else {
            text
        };
        std::fs::write(copy.join(one.file_name()), text).expect("it is copied");
    }
    Fake::new(copy.to_str().expect("a temp path is text"), "1.44")
}

/// Makes `folder` a project of `daemon`.
fn register(daemon: &Daemon, folder: &Path) {
    let mut projects = RegistryStore::default();
    projects.upsert(REPO, &folder.to_string_lossy());
    let file = daemon.store.path().join("repos.toml");
    save_to(&projects, &file).expect("the project is stored");
}

#[tokio::test]
async fn a_compose_file_in_a_project_is_named_by_its_project() {
    let temp = tempfile::tempdir().expect("this test needs a temp dir");
    let fixtures = tempfile::tempdir().expect("this test needs a temp dir");
    let shop = temp.path().join("shop");
    let file = shop.join("deploy/compose.yaml");
    write(&file);
    write(&shop.join("api/Dockerfile"));
    let theirs = engine(fixtures.path(), &file, &shop);
    let daemon = Daemon::new([theirs.place()], AuthState::localhost());
    register(&daemon, &shop);
    let (status, reply) = daemon.get(&path(DAEMON_ID), None).await;
    assert_eq!(status, StatusCode::OK, "{reply}");
    let wanted = json!({ "repo": REPO, "path": "deploy/compose.yaml" });
    assert_eq!(reply["compose"]["file"], wanted, "{reply}");
    let shell = if cfg!(windows) { "powershell" } else { "posix" };
    assert_eq!(reply["run_shell"], shell, "the quotes are of this host");
    crate::golden::check("api-containers-origin", reply, &["/run_shell"]);

    // A project in the answer of a peer is one of that peer.
    let own = Fake::new("docker", "1.44");
    let (peer, port) = peer(&theirs).await;
    register(&peer, &shop);
    let main = main_daemon(&own, &[(PEER, port)]);
    let (status, reply) = main.get(&path(PEER), None).await;
    assert_eq!(status, StatusCode::OK, "{reply}");
    let said = (&reply["daemon"], &reply["compose"]["file"]);
    assert_eq!(said, (&json!(PEER), &wanted), "{reply}");
}

#[test]
fn a_label_path_outside_every_project_is_not_answered() {
    Lines::of_every_thread(tracing::Level::DEBUG, async |lines| {
        let temp = tempfile::tempdir().expect("this test needs a temp dir");
        let fixtures = tempfile::tempdir().expect("this test needs a temp dir");
        let secret = temp.path().join("forbidden-folder");
        let file = secret.join("compose.yaml");
        write(&file);
        write(&secret.join("Dockerfile"));
        let shop = temp.path().join("shop");
        std::fs::create_dir(&shop).expect("a folder is made");
        let engine = engine(fixtures.path(), &file, &secret);
        let daemon = Daemon::new([engine.place()], AuthState::localhost());
        register(&daemon, &shop);
        let (_, reply) = daemon.get(&path(DAEMON_ID), None).await;
        assert_eq!(reply["state"], "ready", "{reply}");
        let compose = json!({ "project": "shop", "service": "api" });
        assert_eq!(reply["compose"], compose, "the names stay");
        assert_eq!(reply.get("dockerfile"), None, "{reply}");
        let log = lines.text();
        assert!(log.contains("looked for a container engine"), "{log}");
        for said in [reply.to_string(), log] {
            assert!(!said.contains("forbidden"), "{said}");
        }
        crate::golden::check("api-containers-origin--rebuilt", reply, &["/run_shell"]);

        register(&daemon, &secret);
        let (_, reply) = daemon.get(&path(DAEMON_ID), None).await;
        let found = [
            &reply["compose"]["file"]["path"],
            &reply["dockerfile"]["path"],
        ];
        assert_eq!(found, ["compose.yaml", "Dockerfile"], "the files are there");
    });
}

#[tokio::test]
async fn an_origin_that_is_not_read_says_why() {
    let (gone, id) = ("f".repeat(64), database());
    let docker = Fake::new("origin", "1.44");
    let failing = Fake::new("origin", "1.44").with("--status", "/images/0a91/history=500");
    let failing = failing.with("--says", r#"{"message":"the words of the engine"}"#);
    let rows = [
        (&docker, path(DAEMON_ID).replace(&id, &gone), "no-container"),
        (
            &docker,
            path(DAEMON_ID).replace(DOCKER, "another"),
            "no-engine",
        ),
        (&failing, path(DAEMON_ID), "not-read"),
    ];
    for (engine, path, wanted) in rows {
        let daemon = Daemon::new([engine.place()], AuthState::localhost());
        let (status, reply) = daemon.get(&path, None).await;
        assert_eq!(status, StatusCode::OK, "{reply}");
        assert_eq!(reply["state"], wanted, "{reply}");
        if wanted == "not-read" {
            let text = &reply["failure"]["engine_text"];
            assert_eq!(text, "the words of the engine", "{reply}");
        }
    }
}
