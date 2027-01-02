//! The removal of volumes and of networks that no container takes along.

use ralphy_containers::{EngineKind, ItemKind, KeptWhy, RemovalTarget};
use serde_json::json;

use super::{confirmed, id, kept, network, removed, rows, volume, World};

const DOCKER: EngineKind = EngineKind::DockerLinux;

#[tokio::test]
async fn a_volume_goes_only_when_no_container_uses_it() {
    let mut world = super::world();
    // One that is stopped uses it too.
    world["containers"][0]["State"] = json!("exited");
    world["volumes"] = json!(["data", "old"].map(|name| volume(name, &json!({}))));
    let engine = World::of(&world, DOCKER).await;
    let names = ["data", "old", "gone"];
    let target = RemovalTarget::Volumes(names.map(str::to_owned).into());
    let plan = engine.plan(&target).await;
    let of = ItemKind::Volume;
    assert_eq!(
        rows(&plan),
        [
            (of, "data", false, false, Some(KeptWhy::UsedBy)),
            (of, "old", true, true, None),
        ]
    );
    let log = engine.fake.log();
    let of_image = |line: &String| line.contains("/images/");
    assert!(!log.iter().any(of_image), "no image is read: {log:?}");

    let items = names.map(|name| confirmed(of, name));
    let report = engine.remove(&target, items.into()).await;
    assert_eq!(removed(&report), ["old", "gone"], "{report}");
    assert_eq!(kept(&report), [("data", "used-by")]);
}

#[tokio::test]
async fn a_network_of_windows_is_not_offered() {
    let mut world = super::world();
    let mut switch = network("8", "Default Switch", &json!({}));
    switch["Driver"] = json!("ics");
    let mut own = network("9", "own", &json!({}));
    own["Driver"] = json!("transparent");
    world["networks"] = json!([switch, own]);
    let engine = World::of(&world, EngineKind::DockerWindows).await;
    let target = RemovalTarget::Networks(vec![id("8"), id("9")]);
    let plan = engine.plan(&target).await;
    let offered: Vec<bool> = plan.iter().map(|one| one.offered).collect();
    assert_eq!(offered, [false, true], "{plan:?}");
}

#[tokio::test]
async fn a_network_of_the_engine_or_in_use_stays() {
    let mut world = super::world();
    let named = [("7", "shop"), ("8", "bridge"), ("9", "old")];
    world["networks"] = json!(named.map(|(letter, name)| network(letter, name, &json!({}))));
    let engine = World::of(&world, DOCKER).await;
    let ids = named.map(|(letter, _)| id(letter));
    let target = RemovalTarget::Networks(ids.to_vec());
    let plan = engine.plan(&target).await;
    let of = ItemKind::Network;
    assert_eq!(
        rows(&plan),
        [
            (of, "shop", false, false, Some(KeptWhy::UsedBy)),
            (of, "bridge", false, false, Some(KeptWhy::BuiltIn)),
            (of, "old", true, true, None),
        ]
    );
    let items = ids.clone().map(|id| confirmed(of, id));
    let report = engine.remove(&target, items.into()).await;
    let [shop, bridge, old] = &ids;
    assert_eq!(removed(&report), [old.as_str()], "{report}");
    assert_eq!(
        kept(&report),
        [(shop.as_str(), "used-by"), (bridge, "built-in")]
    );
}
