//! A name or a tag that leads the engine to another object than the confirmed one.

use ralphy_containers::{EngineKind, ItemKind, KeptWhy, RemovalTarget};
use serde_json::json;

use super::{confirmed, confirmed_image, id, image, kept, removed, volume, web, world, World};

const DOCKER: EngineKind = EngineKind::DockerLinux;
const PODMAN: EngineKind = EngineKind::Podman;

#[tokio::test]
async fn podman_never_removes_a_volume_that_only_looks_like_the_confirmed_one() {
    let mut world = world();
    for (kind, other, is_alike) in [
        (PODMAN, "data_backup", true),
        (PODMAN, "DATA", true),
        (PODMAN, "dat", false),
        (PODMAN, "my_data", false),
        (DOCKER, "data_backup", false),
        (EngineKind::WslContainers, "data_backup", false),
    ] {
        world["volumes"] = json!([volume("data", &json!({})), volume(other, &json!({}))]);
        let engine = World::of(&world, kind).await;
        let plan = engine.plan(&web()).await;
        let data = plan.iter().find(|one| one.name == "data").expect("it");
        let why = is_alike.then_some(KeptWhy::NamedAlike);
        assert_eq!(
            (data.offered, data.why),
            (!is_alike, why),
            "{kind:?} {other}"
        );
        let items = vec![
            confirmed(ItemKind::Container, id("c")),
            confirmed(ItemKind::Volume, "data"),
        ];
        let report = engine.remove(&web(), items).await;
        if is_alike {
            assert_eq!(data.used_by, [other]);
            assert_eq!(kept(&report), [("data", "named-alike")]);
        }
        let left = engine.left().into_iter().filter(|name| name != "shop");
        let wanted = if is_alike {
            vec!["data", other]
        } else {
            vec![other]
        };
        assert_eq!(left.collect::<Vec<_>>(), wanted, "{kind:?}");
    }

    // `_` stands for any character in the later ones.
    world["volumes"] = json!([volume("a_b", &json!({})), volume("a-b2", &json!({}))]);
    world["containers"][0]["Mounts"] = json!([{ "Type": "volume", "Name": "a_b" }]);
    let plan = World::of(&world, PODMAN).await.plan(&web()).await;
    let row = plan.iter().find(|one| one.name == "a_b").expect("it");
    assert_eq!(row.why, Some(KeptWhy::NamedAlike));
}

#[tokio::test]
async fn a_volume_that_gets_a_likeness_after_the_plan_stays() {
    let mut world = world();
    world["containers"][0]["OnStopVolume"] = volume("data_backup", &json!({}));
    let engine = World::of(&world, PODMAN).await;
    let items = vec![
        confirmed(ItemKind::Container, id("c")),
        confirmed(ItemKind::Volume, "data"),
    ];
    let report = engine.remove(&web(), items).await;
    assert_eq!(kept(&report), [("data", "named-alike")]);
    assert_eq!(engine.changes().len(), 2, "{:?}", engine.changes());
}

#[tokio::test]
async fn another_volume_with_the_confirmed_name_stays() {
    let (old, new) = ("2026-12-28T06:00:00Z", "2026-12-28T06:00:01Z");
    let made_at = |created: &str| {
        let mut volume = volume("data", &json!({}));
        volume["CreatedAt"] = json!(created);
        volume
    };
    let mut confirmed_volume = confirmed(ItemKind::Volume, "data");
    confirmed_volume.created = Some(old.to_owned());
    let items = || {
        let container = confirmed(ItemKind::Container, id("c"));
        vec![container, confirmed_volume.clone()]
    };
    // It is another one already in the plan of the removal, or only at its own step.
    let mut late = world();
    late["volumes"] = json!([made_at(old)]);
    let plan = World::of(&late, DOCKER).await.plan(&web()).await;
    let shown = plan.iter().find(|one| one.name == "data").expect("it");
    assert_eq!(shown.created.as_deref(), Some(old));
    let mut early = late.clone();
    early["volumes"] = json!([made_at(new)]);
    let same = late.clone();
    late["containers"][0]["OnStopVolume"] = made_at(new);
    for (world, whys) in [
        (early, vec![("data", "changed")]),
        (late, vec![("data", "changed")]),
        (same, vec![]),
    ] {
        let engine = World::of(&world, DOCKER).await;
        let report = engine.remove(&web(), items()).await;
        assert_eq!(kept(&report), whys);
        assert_eq!(engine.left().len(), 1 + whys.len(), "{:?}", engine.left());
    }

    // A container made with `--rm` would take the other one along.
    let a = id("a");
    let mut world = world();
    world["volumes"][0]["CreatedAt"] = json!(new);
    world["containers"][0]["Inspect"]["HostConfig"]["AutoRemove"] = json!(true);
    let engine = World::of(&world, DOCKER).await;
    let mut volume = confirmed(ItemKind::Volume, a.as_str());
    volume.created = Some(old.to_owned());
    let items = vec![confirmed(ItemKind::Container, id("c")), volume.clone()];
    let report = engine.remove(&web(), items).await;
    assert_eq!(kept(&report)[0], (id("c").as_str(), "changed"));
    assert_eq!(engine.changes(), Vec::<String>::new());
    volume.created = Some(new.to_owned());
    let items = vec![confirmed(ItemKind::Container, id("c")), volume];
    let report = engine.remove(&web(), items).await;
    assert_eq!(removed(&report), [id("c"), a]);
}

#[tokio::test]
async fn a_tag_that_names_another_image_by_now_stays() {
    let mut world = world();
    world["containers"] = json!([]);
    world["images"] = json!([image("1", &["a:1", "b:1"], "")]);
    let target = RemovalTarget::Image(id("1"));
    let items = || vec![confirmed_image("1", &["a:1", "b:1"])];
    let engine = World::of(&world, DOCKER).await;
    let report = engine.remove(&target, items()).await;
    assert_eq!(removed(&report), [id("1")]);

    world["images"][0]["MovedTags"] = json!({ "b:1": format!("sha256:{}", id("2")) });
    let engine = World::of(&world, DOCKER).await;
    let report = engine.remove(&target, items()).await;
    assert_eq!(kept(&report), [(id("1").as_str(), "changed")]);
    assert_eq!(engine.changes(), Vec::<String>::new());
}
