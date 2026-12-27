//! What a list answer holds.

use std::path::Path;

use ralphy_containers::{EngineKind, Limits};
use serde_json::{json, Map, Value};

use crate::Fake;

const LISTED: &str = include_str!("../fixtures/docker/containers_json.json");

#[tokio::test]
async fn a_list_answer_holds_no_value_outside_the_field_list() {
    let fake = Fake::new("docker", "1.44");
    let engine = fake.connect(&Limits::default()).await.expect("it connects");
    let list = engine
        .containers(EngineKind::DockerLinux)
        .await
        .expect("the fake has a list");
    let answer = serde_json::to_value(&list).expect("an answer is JSON");
    // Every value of the fixture that may not be shown has this word.
    assert!(LISTED.matches("forbidden").count() > 20);
    assert!(!answer.to_string().contains("forbidden"), "{answer}");
    assert!(!format!("{list:?}").contains("forbidden"), "{list:?}");
    assert_eq!(
        answer,
        json!({
            "containers": [
                {
                    "id": "a".repeat(64),
                    "name": "shop-db-1",
                    "image": "postgres:17",
                    "command": {
                        "program": "docker-entrypoint.sh",
                        "arguments": { "masked": true },
                    },
                    "state": "running",
                    "status": "Up 3 hours (healthy)",
                    "created": 1_797_721_357,
                    "ports": [
                        {
                            "private": 5432,
                            "public": 15432,
                            "ip": "127.0.0.1",
                            "protocol": "tcp",
                        },
                        { "private": 9000, "public": null, "ip": null, "protocol": "udp" },
                    ],
                    "networks": ["shop_default"],
                    "compose": { "project": "shop", "service": "db" },
                },
                {
                    "id": "b".repeat(64),
                    "name": "scratch",
                    "image": "busybox:1.37",
                    "command": { "program": "sh", "arguments": null },
                    "state": "exited",
                    "status": "Exited (1) 2 days ago",
                    "created": 1_797_721_000,
                    "ports": [],
                    "networks": [],
                    "compose": null,
                },
            ],
            "more": 0,
        })
    );
}

#[tokio::test]
async fn the_list_stops_at_2000_and_counts_the_rest() {
    for (made, kept, more) in [(2_000, 2_000, 0), (2_001, 2_000, 1)] {
        let fixtures = tempfile::tempdir().expect("this test needs a temp dir");
        write_engine_with(made, fixtures.path());
        let fake = Fake::serving(fixtures.path(), "1.44");
        let engine = fake.connect(&Limits::default()).await.expect("it connects");
        let list = engine
            .containers(EngineKind::DockerLinux)
            .await
            .expect("the fake has a list");
        assert_eq!((list.containers.len(), list.more), (kept, more));
        let oldest = list.containers.last().map(|kept| kept.id.as_str());
        assert_eq!(oldest, Some("container-2000"));
    }
}

/// An engine with containers `container-1` to `container-<count>`.
fn write_engine_with(count: usize, fixtures: &Path) {
    let recorded: Vec<Map<String, Value>> =
        serde_json::from_str(LISTED).expect("the fixture is a list of objects");
    let first = recorded.first().expect("the fixture has a container");
    let numbered = (1..=count).map(|number| {
        let mut container = first.clone();
        container.insert("Id".to_owned(), json!(format!("container-{number}")));
        container
    });
    let answer = Value::from_iter(numbered).to_string();
    let version = include_str!("../fixtures/docker/version.json");
    for (name, text) in [("containers_json", answer.as_str()), ("version", version)] {
        std::fs::write(fixtures.join(format!("{name}.json")), text)
            .expect("this test writes its fixtures");
    }
}
