//! What a removal reads of the engine: each step only what it decides on.

use ralphy_containers::{EngineKind, ItemKind, RemovalTarget};

use super::{confirmed, confirmed_image, id, labelled, web, world, World};

/// How many requests of the log are for `path`.
fn reads(log: &[String], path: &str) -> usize {
    let asked = log.iter().filter(|line| {
        let target = line.strip_prefix("GET /v1.44").unwrap_or_default();
        target.split('?').next() == Some(path)
    });
    asked.count()
}

#[tokio::test]
async fn each_step_reads_only_what_it_decides_on() {
    let engine = World::of(&world(), EngineKind::DockerLinux).await;
    let mut items = vec![
        confirmed(ItemKind::Container, id("c")),
        confirmed(ItemKind::Volume, id("a")),
        confirmed(ItemKind::Volume, "data"),
    ];
    let report = engine.remove(&web(), items.clone()).await;
    assert_eq!(report["kept"], serde_json::json!([]));
    let log = engine.fake.log();
    let inspect = format!("/containers/{}/json", id("c"));
    // The first read, and one right before the removal of each volume.
    for (path, times) in [
        ("/containers/json", 3),
        ("/volumes", 3),
        ("/images/json", 0),
        ("/networks", 0),
        (inspect.as_str(), 1),
    ] {
        assert_eq!(reads(&log, path), times, "{path}: {log:?}");
    }

    // The control: an image asks for the images, and for each history once.
    let engine = World::of(&world(), EngineKind::DockerLinux).await;
    items.push(confirmed_image("1", &["app:1"]));
    engine.remove(&web(), items).await;
    let log = engine.fake.log();
    let history = format!("/images/{}/history", id("1"));
    assert_eq!(reads(&log, "/images/json"), 2, "{log:?}");
    assert_eq!(reads(&log, &history), 1, "{log:?}");
}

#[tokio::test]
async fn the_settings_of_a_container_are_read_once_in_a_removal() {
    let shop = serde_json::json!({ "com.docker.compose.project": "shop" });
    let mut helper = labelled(("d", "helper"), &[], &[], &shop);
    helper["Inspect"]["HostConfig"]["NetworkMode"] = format!("container:{}", id("c")).into();
    let mut world = world();
    world["containers"] = serde_json::json!([labelled(("c", "web"), &[], &[], &shop), helper]);
    let engine = World::of(&world, EngineKind::DockerLinux).await;
    let items = ["c", "d"].map(|letter| confirmed(ItemKind::Container, id(letter)));
    let shop = RemovalTarget::Project("shop".to_owned());
    engine.remove(&shop, items.to_vec()).await;
    let log = engine.fake.log();
    // The one that needs the other goes first, so there are two rounds.
    assert_eq!(engine.changes().len(), 4);
    assert_eq!(
        engine.changes()[1],
        format!("DELETE /v1.44/containers/{}", id("d"))
    );
    assert_eq!(reads(&log, "/containers/json"), 2, "{log:?}");
    let inspect = format!("/containers/{}/json", id("c"));
    assert_eq!(reads(&log, &inspect), 1, "{log:?}");
}
