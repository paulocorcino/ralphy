//! What a removal takes, and what it says of the rest.

use std::time::Duration;

use ralphy_containers::{EngineKind, ItemKind, Limits, RemovalProgress, RemovalTarget};
use serde_json::{json, Value};

use super::{confirmed, confirmed_image, container, id, image, volume, web, world, World};

const DOCKER: EngineKind = EngineKind::DockerLinux;
const PODMAN: EngineKind = EngineKind::Podman;
const WSL: EngineKind = EngineKind::WslContainers;

fn kept(report: &Value) -> Vec<(&str, &str)> {
    let kept = report["kept"].as_array().expect("a list").iter();
    kept.filter_map(|one| Some((one["id"].as_str()?, one["why"].as_str()?)))
        .collect()
}

fn removed(report: &Value) -> Vec<String> {
    let removed = report["removed"].as_array().expect("a list").iter();
    removed
        .map(|one| one["id"].as_str().unwrap_or_default().to_owned())
        .collect()
}

#[tokio::test]
async fn a_removal_takes_only_what_was_confirmed() {
    let (c, a) = (id("c"), id("a"));
    let engine = World::of(&world(), DOCKER).await;
    // Another volume is no part of it, also when it is confirmed.
    let items = vec![
        confirmed(ItemKind::Container, c.as_str()),
        confirmed(ItemKind::Volume, a.as_str()),
        confirmed(ItemKind::Network, id("8")),
    ];
    let report = engine.remove(&web(), items).await;
    assert_eq!(removed(&report), [c.as_str(), a.as_str()]);
    assert_eq!(kept(&report), [(id("8").as_str(), "not-part")]);
    assert_eq!(engine.left(), ["shop", "data"]);
    // No force, no volumes of the engine's own choice.
    let wanted = [
        format!("POST /v1.44/containers/{c}/stop"),
        format!("DELETE /v1.44/containers/{c}"),
        format!("DELETE /v1.44/volumes/{a}"),
    ];
    assert_eq!(engine.changes(), wanted);

    // All of it, with an image that has two tags.
    let mut world = world();
    world["images"] = json!([image("1", &["app:1", "app:2"], "2"), image("2", &[], "")]);
    let engine = World::of(&world, DOCKER).await;
    let every = || {
        vec![
            confirmed(ItemKind::Container, c.as_str()),
            confirmed(ItemKind::Network, id("7")),
            confirmed(ItemKind::Volume, a.as_str()),
            confirmed(ItemKind::Volume, "data"),
        ]
    };
    let mut items = every();
    items.push(confirmed_image("1", &["app:1"]));
    let report = engine.remove(&web(), items).await;
    assert_eq!(kept(&report), [(id("1").as_str(), "changed")]);
    assert_eq!(engine.left(), Vec::<String>::new());

    let engine = World::of(&world, DOCKER).await;
    let mut items = every();
    items.push(confirmed_image("1", &["app:1", "app:2"]));
    let report = engine.remove(&web(), items).await;
    assert_eq!(report["kept"], json!([]));
    let images = engine
        .engine
        .objects(DOCKER, ralphy_containers::ObjectKind::Images);
    let (images, _) = images.await.expect("it is read");
    let left = json!(images)["images"].clone();
    assert_eq!(
        left.as_array().map(Vec::len),
        Some(1),
        "the untagged parent stays"
    );
}

#[tokio::test]
async fn each_object_is_looked_at_again_before_it_goes() {
    // A stopped container that uses all of it comes while the other one stops. No engine
    // keeps the network for it.
    let mut world = world();
    let mut late = container("d", "late", &[&id("a"), "data"], &["data"]);
    late["State"] = json!("created");
    world["containers"][0]["OnStop"] = late;
    for kind in [DOCKER, PODMAN, WSL] {
        let mut world = world.clone();
        world["volumes"][0]["Libpod"] = json!({ "Anonymous": true });
        let engine = World::of(&world, kind).await;
        let items = vec![
            confirmed(ItemKind::Container, id("c")),
            confirmed(ItemKind::Network, id("7")),
            confirmed(ItemKind::Volume, id("a")),
            confirmed_image("1", &["app:1"]),
        ];
        let report = engine.remove(&web(), items).await;
        assert_eq!(removed(&report), [id("c")], "{kind:?}");
        let whys = kept(&report);
        assert!(whys.iter().all(|(_, why)| *why == "used-by"), "{whys:?}");
        assert_eq!(report["kept"][0]["used_by"], json!(["late"]));
        assert_eq!(engine.changes().len(), 2, "{:?}", engine.changes());
    }
}

#[tokio::test]
async fn a_half_done_removal_says_what_is_gone() {
    let mut world = world();
    world["containers"][0]["Refuses"] = json!(true);
    let engine = World::of(&world, DOCKER).await;
    let items = vec![
        confirmed(ItemKind::Container, id("c")),
        confirmed(ItemKind::Volume, "data"),
        confirmed(ItemKind::Volume, id("a")),
    ];
    let report = engine.remove(&web(), items.clone()).await;
    let container = json!({
        "kind": "container", "id": id("c"), "why": "refused",
        "engine_text": "it stays", "stopped": true,
    });
    assert_eq!(report["kept"][0], container);
    let whys = kept(&report);
    assert_eq!(
        whys[1..].iter().map(|row| row.1).collect::<Vec<_>>(),
        ["used-by"; 2]
    );

    // One volume that the engine keeps does not hold back the next one.
    let engine = World::of(&super::world(), DOCKER).await;
    let fake = engine.fake.with("--status", "/volumes/data=500");
    let fake = fake.with("--says", r#"{"message":"device busy"}"#);
    let connected = fake.connect(&Limits::default()).await.expect("it connects");
    let engine = World {
        fake,
        engine: connected,
        kind: DOCKER,
    };
    let report = engine.remove(&web(), items).await;
    assert_eq!(removed(&report), [id("c"), id("a")]);
    // Nothing says if the volume is there: not even its inspect answers.
    assert_eq!(
        report["unknown"],
        json!([{ "kind": "volume", "id": "data" }])
    );
}

#[tokio::test]
async fn a_container_that_goes_at_its_stop_waits_for_every_yes() {
    let mut world = world();
    world["containers"][0]["Inspect"]["HostConfig"]["AutoRemove"] = json!(true);
    let engine = World::of(&world, DOCKER).await;
    let items = vec![confirmed(ItemKind::Container, id("c"))];
    let report = engine.remove(&web(), items).await;
    assert_eq!(kept(&report), [(id("c").as_str(), "not-confirmed")]);
    assert_eq!(engine.changes(), Vec::<String>::new());

    let items = vec![
        confirmed(ItemKind::Container, id("c")),
        confirmed(ItemKind::Volume, id("a")),
    ];
    let report = engine.remove(&web(), items).await;
    assert_eq!(removed(&report), [id("c"), id("a")]);
    assert_eq!(
        engine.changes().len(),
        1,
        "only the stop: {:?}",
        engine.changes()
    );
    assert_eq!(engine.left(), ["shop", "data"]);
}

#[tokio::test]
async fn wsl_containers_lose_networks_and_volumes_by_their_program() {
    let mut world = world();
    let networks = &mut world["containers"][0]["NetworkSettings"]["Networks"];
    networks["api"] = json!({ "NetworkID": id("9") });
    let mut api = super::network("9", "api", &json!({}));
    api["MadeByApi"] = json!(true);
    world["networks"] = json!([world["networks"][0], api]);
    let engine = World::of(&world, WSL).await;
    let items = vec![
        confirmed(ItemKind::Container, id("c")),
        confirmed(ItemKind::Network, id("7")),
        confirmed(ItemKind::Network, id("9")),
        confirmed(ItemKind::Volume, "data"),
    ];
    let report = engine.remove(&web(), items).await;
    assert_eq!(report["kept"], json!([]));
    let (seven, nine) = (id("7"), id("9"));
    let wanted = [
        format!("wslc network remove {seven}"),
        format!("wslc network remove {nine}"),
        format!("DELETE /v1.44/networks/{nine}"),
        "wslc volume remove data".to_owned(),
    ];
    assert_eq!(engine.changes()[2..], wanted);
    assert_eq!(engine.left(), [id("a")]);
}

#[tokio::test]
async fn podman_loses_an_image_only_with_its_parents() {
    let mut world = world();
    world["containers"] = json!([]);
    world["images"] = json!([image("1", &["app:1"], "2"), image("2", &[], "")]);
    let target = RemovalTarget::Image(id("1"));
    let engine = World::of(&world, PODMAN).await;
    let report = engine
        .remove(&target, vec![confirmed_image("1", &["app:1"])])
        .await;
    assert_eq!(kept(&report), [(id("1").as_str(), "not-confirmed")]);
    assert_eq!(engine.changes(), Vec::<String>::new());

    let items = vec![
        confirmed(ItemKind::Image, id("2")),
        confirmed_image("1", &["app:1"]),
    ];
    let report = engine.remove(&target, items).await;
    assert_eq!(removed(&report), [id("2"), id("1")]);
    assert_eq!(engine.changes().len(), 1);
}

#[tokio::test]
async fn containers_that_need_others_go_first() {
    let mut world = world();
    let label = json!({ "com.docker.compose.project": "shop" });
    let mut helper = container("d", "helper", &[], &[]);
    helper["Inspect"]["HostConfig"]["NetworkMode"] = json!(format!("container:{}", id("c")));
    helper["Labels"] = label.clone();
    world["containers"][0]["Labels"] = label;
    world["containers"] = json!([world["containers"][0], helper]);
    let engine = World::of(&world, PODMAN).await;
    let target = RemovalTarget::Project("shop".to_owned());
    let items = ["c", "d"].map(|letter| confirmed(ItemKind::Container, id(letter)));
    let report = engine.remove(&target, items.clone().into()).await;
    assert_eq!(report["kept"], json!([]));
    let gone = |line: &String| line.starts_with("DELETE");
    let order: Vec<String> = engine.changes().into_iter().filter(gone).collect();
    let wanted = ["d", "c"].map(|letter| format!("DELETE /v1.40/containers/{}", id(letter)));
    assert_eq!(order, wanted);

    // Without the other one it stays, and it is not stopped.
    let engine = World::of(&world, PODMAN).await;
    let [web, _] = items;
    let report = engine.remove(&target, vec![web]).await;
    assert_eq!(kept(&report), [(id("c").as_str(), "needed-by")]);
    assert_eq!(engine.changes(), Vec::<String>::new());
}

#[tokio::test]
async fn two_removals_of_one_container_do_no_harm() {
    let mut world = world();
    world["containers"][0]["StopMs"] = json!(200);
    let engine = World::of(&world, DOCKER).await;
    let items = || vec![confirmed(ItemKind::Container, id("c"))];
    let target = web();
    let (one, two) = tokio::join!(
        engine.remove(&target, items()),
        engine.remove(&target, items())
    );
    for report in [one, two] {
        assert_eq!(removed(&report), [id("c")], "{report}");
    }
    assert_eq!(engine.left(), ["shop", id("a").as_str(), "data"]);

    // Docker answers 409 while the other call still removes it.
    world["containers"][0]["LeavingMs"] = json!(300);
    let engine = World::of(&world, DOCKER).await;
    let report = engine.remove(&target, items()).await;
    assert_eq!(removed(&report), [id("c")], "{report}");
}

#[tokio::test]
async fn what_is_not_known_is_said() {
    let mut world = world();
    world["containers"][0]["StopMs"] = json!(4_000);
    world["volumes"] = json!([volume("data", &json!({}))]);
    let limits = Limits {
        longest_operation: Duration::from_millis(1500),
        ..Limits::default()
    };
    let engine = World::within(&world, DOCKER, &limits).await;
    let items = vec![
        confirmed(ItemKind::Container, id("c")),
        confirmed(ItemKind::Volume, "data"),
    ];
    let report = engine.remove(&web(), items.clone()).await;
    assert_eq!(
        report["unknown"],
        json!([{ "kind": "container", "id": id("c") }])
    );
    assert_eq!(kept(&report), [("data", "no-time")]);
    assert_eq!(report["removed"], json!([]));

    // The other call that removes it does not end in time.
    let mut leaving = super::world();
    leaving["containers"][0]["LeavingMs"] = json!(60_000);
    let limits = Limits {
        after_stop: Duration::from_millis(100),
        ..Limits::default()
    };
    let engine = World::within(&leaving, DOCKER, &limits).await;
    let report = engine.remove(&web(), vec![items[0].clone()]).await;
    assert_eq!(report["unknown"][0]["id"], id("c"), "{report}");

    // A daemon that stops begins nothing.
    let engine = World::of(&super::world(), DOCKER).await;
    let progress = RemovalProgress::of(items);
    let on = (DOCKER, None);
    let done = engine.engine.remove(on, &web(), &progress, &|| true).await;
    assert_eq!(done, Ok(()));
    let report = json!(progress.report(true));
    assert!(
        kept(&report).iter().all(|row| row.1 == "stopping"),
        "{report}"
    );
    assert_eq!(report["kept"].as_array().map(Vec::len), Some(2));
    assert_eq!(engine.changes(), Vec::<String>::new());
}
