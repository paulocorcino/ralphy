//! What the detail of a container holds.

use std::path::Path;

use ralphy_containers::{ContainerDetail, EngineKind, Limits};
use serde_json::{json, Value};

use crate::Fake;

const INSPECTED: &str = include_str!(concat!(
    "../fixtures/docker/containers_",
    "aaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaa",
    "_json.json"
));
const MIB: usize = 1024 * 1024;

async fn detail_of(fake: &Fake, letter: &str) -> ContainerDetail {
    let engine = fake.connect(&Limits::default()).await.expect("it connects");
    let detail = engine
        .detail(EngineKind::DockerLinux, &letter.repeat(64))
        .await;
    detail.expect("the fake has the container")
}

#[tokio::test]
async fn a_detail_answer_masks_every_value_outside_the_list() {
    // Each value of the fixture that may not be shown has this word and its own.
    assert!(INSPECTED.matches("forbidden").count() > 60);
    let detail = detail_of(&Fake::new("docker", "1.44"), "a").await;
    let answer = json!(detail);
    assert!(!answer.to_string().contains("forbidden"), "{answer}");
    assert!(!format!("{detail:?}").contains("forbidden"), "{detail:?}");

    let masked = json!({ "masked": true });
    let label = |key: &str| json!({ "key": key, "value": masked });
    let wanted = json!({
        "id": "a".repeat(64),
        "name": "shop-db-1",
        "image": "postgres:17",
        "command": { "program": "docker-entrypoint.sh", "arguments": masked },
        "state": "running",
        "exit_code": null,
        "created": 1_797_757_357,
        "started": 1_797_757_358,
        "finished": null,
        "health": {
            "status": "healthy",
            "failing": 0,
            "check": masked,
            "interval_ms": 10_000,
            "last": { "ended": 1_797_768_011, "exit_code": 0, "output": masked },
        },
        "restart": { "policy": "on-failure", "retries": 5, "count": 2 },
        "auto_remove": false,
        "limits": { "cpus": 1.5, "memory": 536_870_912, "pids": 200 },
        "compose": { "project": "shop", "service": "db" },
        "ports": [
            { "private": 5432, "public": 15432, "ip": "127.0.0.1", "protocol": "tcp" },
            { "private": 9000, "public": null, "ip": null, "protocol": "udp" },
        ],
        "networks": ["shop_default"],
        "mounts": [
            {
                "kind": "bind",
                "name": null,
                "source": masked,
                "destination": "/etc/postgres",
                "read_only": true,
            },
            {
                "kind": "volume",
                "name": "shop_data",
                "source": masked,
                "destination": "/var/lib/postgresql/data",
                "read_only": false,
            },
        ],
        "environment": [
            { "name": "POSTGRES_PASSWORD", "value": masked },
            { "name": "PATH", "value": masked },
            { "name": "EMPTY", "value": masked },
            { "name": "NO_VALUE", "value": null },
        ],
        "labels": [
            label("com.docker.compose.project"),
            label("com.docker.compose.project.working_dir"),
            label("com.docker.compose.service"),
            label("com.microsoft.wsl.container.metadata"),
            label("example.token"),
        ],
        "truncated": false,
    });
    assert_eq!(answer, wanted);
}

#[tokio::test]
async fn the_detail_of_podman_3_4_is_read() {
    let detail = json!(detail_of(&Fake::new("podman", "1.40"), "c").await);
    assert_eq!(detail["state"], "running");
    assert_eq!(detail["health"], Value::Null);
    assert_eq!(detail["restart"]["policy"], "no");
    // It has the CPU limit as a quota.
    let limits = json!({ "cpus": 0.5, "memory": null, "pids": 2048 });
    assert_eq!(detail["limits"], limits);
    assert_eq!(detail["ports"][0]["public"], 16379);
    assert_eq!(detail["ports"][0]["ip"], Value::Null);
    assert_eq!(detail["mounts"][0]["name"], Value::Null);
}

#[tokio::test]
async fn the_detail_says_that_a_stop_removes_the_container() {
    let mut inspected: Value = serde_json::from_str(INSPECTED).expect("the fixture is JSON");
    inspected["HostConfig"]["AutoRemove"] = json!(true);
    assert!(detail_of_inspected(&inspected).await.auto_remove);
}

#[tokio::test]
async fn a_command_line_in_one_word_shows_only_its_program() {
    let mut inspected: Value = serde_json::from_str(INSPECTED).expect("the fixture is JSON");
    inspected["Path"] = json!("cmd /S /C run --password forbidden");
    inspected["Args"] = json!([]);
    let command = json!(detail_of_inspected(&inspected).await.command);
    let wanted = json!({ "program": "cmd", "arguments": { "masked": true } });
    assert_eq!(command, wanted);
}

#[tokio::test]
async fn a_detail_answer_is_cut_at_1_mib() {
    let mut inspected: Value = serde_json::from_str(INSPECTED).expect("the fixture is JSON");
    let name = "N".repeat(1000);
    let variables = |count: usize| json!(vec![format!("{name}=value"); count]);

    inspected["Config"]["Env"] = variables(900);
    let whole = detail_of_inspected(&inspected).await;
    assert_eq!((whole.environment.len(), whole.truncated), (900, false));

    inspected["Config"]["Env"] = variables(2_000);
    let cut = detail_of_inspected(&inspected).await;
    let size = json!(cut).to_string().len();
    assert!(size <= MIB, "{size} bytes");
    assert!(
        size > MIB - 4096,
        "no more is cut than has to be: {size} bytes"
    );
    assert!(cut.truncated, "the answer says so");
    assert_eq!(cut.environment.last().map(|last| &last.name), Some(&name));
    assert_eq!(cut.mounts.len(), 2, "the short lists stay whole");
}

async fn detail_of_inspected(inspected: &Value) -> ContainerDetail {
    let fixtures = tempfile::tempdir().expect("this test needs a temp dir");
    let file = format!("containers_{}_json.json", "a".repeat(64));
    let docker = Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/fixtures/docker");
    let version = std::fs::read_to_string(docker.join("version.json"));
    let version = version.expect("the fixture reads");
    for (name, text) in [
        (file, inspected.to_string()),
        ("version.json".into(), version),
    ] {
        std::fs::write(fixtures.path().join(name), text).expect("a fixture is written");
    }
    detail_of(&Fake::serving(fixtures.path(), "1.44"), "a").await
}
