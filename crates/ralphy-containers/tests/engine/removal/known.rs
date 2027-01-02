//! What a removal says when it was cut, or when the engine gives no answer.

use std::time::Duration;

use ralphy_containers::{EngineKind, Halt, ItemKind, Limits, RemovalTarget};
use serde_json::json;

use super::{confirmed, confirmed_image, id, image, removed, web, world, World};

const DOCKER: EngineKind = EngineKind::DockerLinux;
const PODMAN: EngineKind = EngineKind::Podman;

fn cut_after(ms: u64) -> Limits {
    Limits {
        longest_operation: Duration::from_millis(ms),
        ..Limits::default()
    }
}

#[tokio::test]
async fn what_goes_with_an_item_is_as_unknown_as_that_item() {
    let mut world = world();
    world["containers"][0]["Inspect"]["HostConfig"]["AutoRemove"] = json!(true);
    let items = || {
        vec![
            confirmed(ItemKind::Container, id("c")),
            confirmed(ItemKind::Volume, id("a")),
            confirmed(ItemKind::Volume, "data"),
        ]
    };
    let volume = json!({ "kind": "volume", "id": id("a") });
    // The daemon stops right after the stop of the container: the volume had no turn.
    let engine = World::of(&world, DOCKER).await;
    let ends = || (engine.changes().len() == 1).then_some(Halt::Ending);
    let report = engine.remove_until(&web(), items(), &ends).await;
    assert_eq!(removed(&report), [id("c")]);
    assert_eq!(report["unknown"], json!([volume]));
    let kept = json!([{ "kind": "volume", "id": "data", "why": "stopping" }]);
    assert_eq!(report["kept"], kept);

    // The stop itself is cut.
    world["containers"][0]["StopMs"] = json!(4_000);
    let engine = World::within(&world, DOCKER, &cut_after(1_500)).await;
    let report = engine.remove(&web(), items()).await;
    let container = json!({ "kind": "container", "id": id("c") });
    assert_eq!(report["unknown"], json!([container, volume]));
    assert_eq!(report["kept"][0]["why"], "no-time");

    // Podman takes a parent with no tag along with its image.
    world["containers"] = json!([]);
    world["images"] = json!([image("1", &["app:1"], "2"), image("2", &[], "")]);
    let engine = World::within(&world, PODMAN, &cut_after(1_500)).await;
    let silent = format!("/images/{}=1", id("1"));
    let engine = engine.with("--silent-at", &silent).await;
    let items = vec![
        confirmed_image("1", &["app:1"]),
        confirmed(ItemKind::Image, id("2")),
    ];
    let report = engine.remove(&RemovalTarget::Image(id("1")), items).await;
    let unknown = ["1", "2"].map(|letter| json!({ "kind": "image", "id": id(letter) }));
    assert_eq!(report["unknown"], json!(unknown), "{report}");
}

#[tokio::test]
async fn an_unknown_item_keeps_what_is_known_of_it() {
    // The engine says that the stop removes the container, and it is still there.
    let mut world = world();
    world["containers"][0]["Inspect"]["HostConfig"]["AutoRemove"] = json!(true);
    world["containers"][0]["Survives"] = json!(true);
    let limits = Limits {
        after_stop: Duration::from_millis(300),
        ..Limits::default()
    };
    let engine = World::within(&world, DOCKER, &limits).await;
    let items = vec![
        confirmed(ItemKind::Container, id("c")),
        confirmed(ItemKind::Volume, id("a")),
    ];
    let report = engine.remove(&web(), items).await;
    let container = json!([{ "kind": "container", "id": id("c"), "stopped": true }]);
    assert_eq!(report["unknown"], container, "{report}");
    assert_eq!(engine.changes().len(), 1, "it is left to its engine");

    // The last call of an image is cut after one tag went.
    world["containers"] = json!([]);
    world["images"] = json!([image("1", &["a:1", "b:1"], "")]);
    let engine = World::within(&world, DOCKER, &cut_after(1_500)).await;
    let silent = format!("/images/{}=1", id("1"));
    let engine = engine.with("--silent-at", &silent).await;
    let target = RemovalTarget::Image(id("1"));
    let items = vec![confirmed_image("1", &["a:1", "b:1"])];
    let report = engine.remove(&target, items).await;
    let image = json!([{ "kind": "image", "id": id("1"), "tags_gone": ["b:1"] }]);
    assert_eq!(report["unknown"], image, "{report}");
}

#[tokio::test]
async fn a_container_that_is_only_stopped_when_the_daemon_ends_is_kept() {
    let engine = World::of(&world(), DOCKER).await;
    let ends = || (engine.changes().len() == 1).then_some(Halt::Ending);
    let items = vec![confirmed(ItemKind::Container, id("c"))];
    let report = engine.remove_until(&web(), items, &ends).await;
    let container = json!({
        "kind": "container", "id": id("c"), "why": "stopping", "stopped": true,
    });
    assert_eq!(report["kept"], json!([container]), "{report}");
    assert_eq!(engine.changes().len(), 1, "{:?}", engine.changes());
}
