//! The removal of several containers, and one that the operator stops.

use ralphy_containers::{EngineKind, Halt, ItemKind, RemovalTarget};
use serde_json::{json, Value};

use super::{confirmed, container, id, kept, removed, volume, web, World};

const DOCKER: EngineKind = EngineKind::DockerLinux;

/// `web` and `other` share the volume `data`; `third` uses it too when `is_used`.
fn shared(is_used: bool) -> Value {
    let mut world = super::world();
    let with_data = |letter: &str, name: &str| container(letter, name, &["data"], &[]);
    let mut containers = vec![with_data("c", "web"), with_data("d", "other")];
    if is_used {
        containers.push(with_data("e", "third"));
    }
    let fields = world.as_object_mut().expect("a world is an object");
    fields.insert("containers".to_owned(), json!(containers));
    fields.insert("volumes".to_owned(), json!([volume("data", &json!({}))]));
    world
}

#[tokio::test]
async fn a_volume_is_offered_when_all_that_use_it_go() {
    let both = RemovalTarget::Containers(vec![id("c"), id("d")]);
    for (target, is_used, offered) in [
        (both.clone(), false, true),
        (both, true, false),
        (RemovalTarget::Containers(vec![id("c")]), false, false),
    ] {
        let engine = World::of(&shared(is_used), DOCKER).await;
        let plan = engine.plan(&target).await;
        let data = plan.iter().find(|item| item.id == "data");
        let data = data.expect("the volume is in the plan");
        assert_eq!(data.offered, offered, "{target:?} {is_used}: {data:?}");
    }
}

#[tokio::test]
async fn a_cancel_lets_a_container_that_stops_go_and_begins_nothing_more() {
    let engine = World::of(&super::world(), DOCKER).await;
    let items = vec![
        confirmed(ItemKind::Container, id("c")),
        confirmed(ItemKind::Volume, "data"),
    ];
    let has_begun = || !engine.changes().is_empty();
    let report = engine
        .remove_until(&web(), items, &|| has_begun().then_some(Halt::Cancelled))
        .await;
    assert_eq!(removed(&report), [id("c")], "{report}");
    assert_eq!(kept(&report), [("data", "cancelled")]);
}

#[tokio::test]
async fn a_cancel_stops_no_container_of_the_next_round() {
    let mut world = super::world();
    let mut helper = container("d", "helper", &[], &[]);
    helper["Inspect"]["HostConfig"]["NetworkMode"] = json!(format!("container:{}", id("c")));
    world["containers"] = json!([world["containers"][0], helper]);
    let engine = World::of(&world, DOCKER).await;
    let both = RemovalTarget::Containers(vec![id("c"), id("d")]);
    let items = ["c", "d"].map(|letter| confirmed(ItemKind::Container, id(letter)));
    let has_begun = || !engine.changes().is_empty();
    let report = engine
        .remove_until(&both, items.into(), &|| {
            has_begun().then_some(Halt::Cancelled)
        })
        .await;
    assert_eq!(removed(&report), [id("d")], "{report}");
    assert_eq!(kept(&report), [(id("c").as_str(), "cancelled")]);
    let of_web = |line: &String| line.contains(&id("c"));
    assert!(!engine.changes().iter().any(of_web), "it runs as before");
}
