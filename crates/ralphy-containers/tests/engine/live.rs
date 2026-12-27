//! The events of an engine, and the load of its containers.

use std::path::Path;

use futures_util::StreamExt as _;
use ralphy_containers::{EngineError, Limits};
use serde_json::json;

use crate::{Fake, PATIENCE};

const STATS: &str = include_str!(concat!(
    "../fixtures/docker/containers_",
    "aaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaa",
    "_stats.json"
));

#[tokio::test]
async fn only_an_event_that_changes_a_list_is_a_change() {
    let fake = Fake::new("docker", "1.44");
    let engine = fake.connect(Limits::default()).await.expect("it connects");
    let mut changes = engine.changes();
    let heard = async {
        let mut heard = Vec::new();
        while let Some(change) = changes.next().await {
            heard.push(change);
        }
        heard
    };
    let said = async {
        fake.wait_for("streaming", 1).await;
        fake.say(&[
            r#"{"Type":"container","Action":"exec_start: sh","Actor":{"ID":"c1"}}"#,
            r#"{"Type":"config","Action":"create","Actor":{"ID":"c2"}}"#,
            r#"{"Type":"container","Action":"start","Actor":{"ID":"c1"}}"#,
            r#"{"Type":"image","Action":"pull","Actor":{"ID":"busybox:1.37"}}"#,
            r#"{"Type":"volume","Action":"create","Actor":{"ID":"data"}}"#,
            r#"{"Type":"network","Action":"destroy","Actor":{"ID":"n1"}}"#,
            "end",
        ]);
    };
    let both = async { tokio::join!(heard, said).0 };
    let heard = tokio::time::timeout(PATIENCE, both).await;
    let heard = heard.expect("the stream ends");
    // The fake ends with no last chunk, as an engine that stops does.
    let (last, changes) = heard.split_last().expect("the end is told");
    assert_eq!(changes, [Ok(()); 4], "not the exec and not the config");
    assert_eq!(*last, Err(EngineError::NotReachable));
}

#[tokio::test]
async fn cpu_percent_comes_from_two_samples() {
    let fake = Fake::new("docker", "1.44");
    let engine = fake.connect(Limits::default()).await.expect("it connects");
    let first = engine.load(None).await.expect("the fake has the stats");
    let second = engine.load(Some(&first)).await.expect("and once more");
    let mut wanted = json!([{
        "id": "a".repeat(64),
        "cpu": null,
        "memory": 67_108_864,
        "memory_limit": 16_729_772_032_u64,
        "net_in": 2000,
        "net_out": 1000,
        "disk_read": 5120,
        "disk_write": 8192,
        "pids": 7,
    }]);
    assert_eq!(json!(first.containers), wanted, "one sample has no percent");
    // 7.5 s of CPU in 5 s.
    wanted[0]["cpu"] = json!(150.0);
    assert_eq!(json!(second.containers), wanted);
}

#[tokio::test]
async fn a_load_sample_reads_at_most_50_containers() {
    let running: Vec<_> = (0..60)
        .map(|n| json!({ "Id": format!("c{n}"), "State": "running" }))
        .collect();
    let fixtures = tempfile::tempdir().expect("this test needs a temp dir");
    let write = |name: &str, text: &str| {
        std::fs::write(fixtures.path().join(name), text).expect("a fixture is written");
    };
    write("containers_json.json", &json!(running).to_string());
    for n in 0..60 {
        write(&format!("containers_c{n}_stats.json"), STATS);
    }
    let docker = Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/fixtures/docker");
    let version = std::fs::read_to_string(docker.join("version.json"));
    write("version.json", &version.expect("the fixture reads"));

    let fake = Fake::serving(fixtures.path(), "1.44");
    let engine = fake.connect(Limits::default()).await.expect("it connects");
    let sample = engine.load(None).await.expect("the fake has the stats");
    assert_eq!(sample.containers.len(), 50);
    let asked = fake.requests();
    let asked = asked.iter().filter(|line| line.contains("/stats")).count();
    assert_eq!(asked, 50);
}
