//! A name or a tag that leads the engine to another object than the confirmed one.

use std::time::Duration;

use ralphy_containers::{ConfirmedItem, EngineKind, ItemKind, Limits, RemovalTarget};
use serde_json::{json, Value};

use super::{confirmed, confirmed_image, id, image, kept, removed, volume, web, world, World};

const DOCKER: EngineKind = EngineKind::DockerLinux;
const PODMAN: EngineKind = EngineKind::Podman;

/// The volume `name`, which another program removes after `lists` lists.
fn leaving(name: &str, lists: u32) -> Value {
    let mut volume = volume(name, &json!({}));
    let fields = volume.as_object_mut().expect("an object");
    fields.insert("GoneAfterLists".to_owned(), json!(lists));
    volume
}

fn web_and_data() -> Vec<ConfirmedItem> {
    let container = confirmed(ItemKind::Container, id("c"));
    vec![container, confirmed(ItemKind::Volume, "data")]
}

#[tokio::test]
async fn a_volume_whose_name_is_the_start_of_another_one_goes_alone() {
    let mut world = world();
    for other in ["data_backup", "DATA"] {
        world["volumes"] = json!([volume("data", &json!({})), volume(other, &json!({}))]);
        let engine = World::of(&world, PODMAN).await;
        let plan = engine.plan(&web()).await;
        let data = plan.iter().find(|one| one.name == "data").expect("it");
        assert_eq!((data.offered, data.selected, data.why), (true, false, None));
        let report = engine.remove(&web(), web_and_data()).await;
        assert_eq!(removed(&report), [id("c"), "data".to_owned()], "{report}");
        assert_eq!(report.get("gone_too"), None);
        assert_eq!(report.get("alike_unchecked"), None);
        assert_eq!(engine.left(), ["shop", other]);
    }
}

#[tokio::test]
async fn podman_never_removes_a_volume_that_only_looks_like_the_confirmed_one() {
    let mut world = world();
    // It goes after the second look of the removal: only the list right before the call
    // can say so.
    world["volumes"] = json!([leaving("data", 2), volume("data_backup", &json!({}))]);
    let engine = World::of(&world, PODMAN).await;
    let report = engine.remove(&web(), web_and_data()).await;
    assert_eq!(removed(&report), [id("c"), "data".to_owned()], "{report}");
    assert_eq!(engine.changes().len(), 2, "{:?}", engine.changes());
    assert_eq!(engine.left(), ["shop", "data_backup"]);

    // Another one has the name by then.
    let created = "2026-12-28T06:00:01Z";
    world["volumes"][0] = volume("data", &json!({}));
    world["volumes"][0]["CreatedAfterLists"] = json!([2, created]);
    let engine = World::of(&world, PODMAN).await;
    let report = engine.remove(&web(), web_and_data()).await;
    assert_eq!(kept(&report), [("data", "changed")]);
    assert_eq!(engine.changes().len(), 2, "{:?}", engine.changes());
}

#[tokio::test]
async fn a_volume_that_goes_between_the_check_and_the_call_is_told() {
    let mut world = world();
    for other in ["data_backup", "data.old"] {
        world["volumes"] = json!([leaving("data", 3), volume(other, &json!({}))]);
        let engine = World::of(&world, PODMAN).await;
        let report = engine.remove(&web(), web_and_data()).await;
        assert_eq!(report["gone_too"], json!([other]), "{report}");
        assert_eq!(engine.left(), ["shop"]);
    }

    // One that the engine never takes for it is not told of, also when it goes.
    world["volumes"] = json!([volume("data", &json!({})), leaving("my_data", 3)]);
    let engine = World::of(&world, PODMAN).await;
    let report = engine.remove(&web(), web_and_data()).await;
    assert_eq!(engine.left(), ["shop"]);
    assert_eq!(report.get("gone_too"), None);

    // Later ones take any character for `_`, and any case for a letter.
    world["containers"][0]["Mounts"] = json!([{ "Type": "volume", "Name": "a_b" }]);
    world["volumes"] = json!([volume("a_b", &json!({})), leaving("A-b2", 3)]);
    let engine = World::of(&world, PODMAN).await;
    let mut items = web_and_data();
    items[1].id = "a_b".to_owned();
    let report = engine.remove(&web(), items).await;
    assert_eq!(report["gone_too"], json!(["A-b2"]), "{report}");
}

#[tokio::test]
async fn a_look_for_the_others_that_ends_early_is_told() {
    let short = Duration::from_millis(3_000);
    let fails = Limits {
        call: short,
        ..Limits::default()
    };
    let is_cut = Limits {
        longest_operation: short,
        ..Limits::default()
    };
    // The fourth list is the one after the call.
    for (limits, other, said) in [
        (fails, "data_backup", Some(&json!(true))),
        (is_cut, "data_backup", Some(&json!(true))),
        // Podman never takes this one for it, so nobody looks.
        (is_cut, "my_data", None),
    ] {
        let mut world = world();
        world["volumes"] = json!([volume("data", &json!({})), volume(other, &json!({}))]);
        let engine = World::within(&world, PODMAN, &limits).await;
        let engine = engine.with("--silent-at", "/volumes=4").await;
        let report = engine.remove(&web(), web_and_data()).await;
        assert_eq!(removed(&report), [id("c"), "data".to_owned()], "{report}");
        assert_eq!(report["unknown"], json!([]));
        assert_eq!(report.get("alike_unchecked"), said);
        assert_eq!(report.get("gone_too"), None);
    }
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

#[tokio::test]
async fn an_image_that_got_a_tag_before_its_step_is_kept_whole() {
    let mut world = world();
    world["containers"] = json!([]);
    world["images"] = json!([image("1", &["a:1", "b:1"], "")]);
    world["images"][0]["TagsAfterLists"] = json!([1, ["a:1", "b:1", "c:1"]]);
    let target = RemovalTarget::Image(id("1"));
    let engine = World::of(&world, DOCKER).await;
    let items = vec![confirmed_image("1", &["a:1", "b:1"])];
    let report = engine.remove(&target, items).await;
    assert_eq!(kept(&report), [(id("1").as_str(), "changed")]);
    assert_eq!(engine.changes(), Vec::<String>::new());
}
