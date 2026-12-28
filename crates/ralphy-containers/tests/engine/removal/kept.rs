//! What a second look keeps, and what it asks of WSL containers.

use std::time::Duration;

use ralphy_containers::{EngineKind, ItemKind, KeptWhy, Limits, RemovalTarget};
use serde_json::{json, Value};

use super::{anonymous, confirmed, confirmed_image, container, id, image, kept};
use super::{labelled, network, removed, rows, volume, web, world, World};

const DOCKER: EngineKind = EngineKind::DockerLinux;
const WSL: EngineKind = EngineKind::WslContainers;

/// Limits where the wait for the end of a stop is short.
fn hasty() -> Limits {
    Limits {
        after_stop: Duration::from_millis(300),
        ..Limits::default()
    }
}

#[tokio::test]
async fn a_wsl_container_with_no_word_on_rm_is_removed_after_its_stop() {
    let (c, a) = (id("c"), id("a"));
    let mut world = world();
    world["containers"][0]["Inspect"]["Config"]["Labels"] = json!({});
    let both = || {
        let container = confirmed(ItemKind::Container, c.as_str());
        vec![container, confirmed(ItemKind::Volume, a.as_str())]
    };
    let engine = World::within(&world, WSL, &hasty()).await;
    let plan = engine.plan(&web()).await;
    let row = plan.iter().find(|one| one.name == a).expect("the volume");
    assert_eq!(row.why, Some(KeptWhy::GoesWithContainer));

    // The stop may take the volume, so nothing is stopped without a yes for it.
    let report = engine.remove(&web(), both()[..1].to_vec()).await;
    assert_eq!(kept(&report), [(c.as_str(), "not-confirmed")]);
    assert_eq!(engine.changes(), Vec::<String>::new());

    let report = engine.remove(&web(), both()).await;
    assert_eq!(removed(&report), [c.as_str(), a.as_str()], "{report}");
    let wanted = [
        format!("POST /v1.44/containers/{c}/stop"),
        format!("DELETE /v1.44/containers/{c}"),
        format!("wslc volume remove {a}"),
    ];
    assert_eq!(engine.changes(), wanted);

    // The engine keeps it: it is stopped now, and the reply says so.
    world["containers"][0]["Refuses"] = json!(true);
    let engine = World::within(&world, WSL, &hasty()).await;
    let report = engine.remove(&web(), both()).await;
    let one = &report["kept"][0];
    assert_eq!(
        (&one["why"], &one["stopped"]),
        (&json!("refused"), &json!(true))
    );
}

#[tokio::test]
async fn an_image_that_another_one_goes_on_from_is_not_offered() {
    let line = |by: &str| {
        json!({ "Id": "<missing>", "Created": 5, "CreatedBy": by, "Tags": null,
            "Size": 1, "Comment": "" })
    };
    let mut world = world();
    world["containers"] = json!([]);
    // The newest line is the first one. No image names a parent.
    let histories = [
        json!([line("CMD"), line("ADD")]),
        json!([line("RUN"), line("CMD"), line("ADD")]),
        json!([line("RUN"), line("ADD")]),
    ];
    let named = [("1", "base:1"), ("2", "app:1"), ("3", "other:1")];
    let images = named.iter().zip(histories).map(|((letter, tag), history)| {
        let mut image = image(letter, &[tag], "");
        image["History"] = history;
        image
    });
    world["images"] = images.collect::<Vec<Value>>().into();
    let base = RemovalTarget::Image(id("1"));
    let engine = World::of(&world, DOCKER).await;
    let plan = engine.plan(&base).await;
    assert_eq!(
        (plan[0].offered, plan[0].why),
        (false, Some(KeptWhy::BuiltOn))
    );
    assert_eq!(plan[0].used_by, ["app:1"]);
    let free = engine.plan(&RemovalTarget::Image(id("3"))).await;
    assert!(free[0].offered);
    let report = engine
        .remove(&base, vec![confirmed_image("1", &["base:1"])])
        .await;
    assert_eq!(kept(&report), [(id("1").as_str(), "built-on")]);
    assert_eq!(engine.changes(), Vec::<String>::new());

    // A history that nobody can read may be that of an image built on it.
    let unread = format!("/images/{}/history=500", id("2"));
    let engine = engine.with("--status", &unread).await;
    let plan = engine.plan(&RemovalTarget::Image(id("3"))).await;
    assert_eq!(
        (plan[0].offered, plan[0].why),
        (false, Some(KeptWhy::HistoryNotRead))
    );
}

#[tokio::test]
async fn one_history_with_no_answer_holds_back_the_images_only() {
    let mut world = world();
    let images = [image("1", &["app:1"], ""), image("2", &["big:1"], "")];
    world["images"] = json!(images);
    let limits = Limits {
        extra: Duration::from_millis(700),
        ..Limits::default()
    };
    let engine = World::within(&world, DOCKER, &limits).await;
    let silent = format!("/images/{}/history=1", id("2"));
    let engine = engine.with("--silent-at", &silent).await;
    let plan = engine.plan(&web()).await;
    let wanted = [
        (ItemKind::Container, "web", true, true, None),
        (ItemKind::Network, "shop", true, false, None),
        (ItemKind::Volume, &id("a"), true, true, None),
        (ItemKind::Volume, "data", true, false, None),
        (
            ItemKind::Image,
            "app:1",
            false,
            false,
            Some(KeptWhy::HistoryNotRead),
        ),
    ];
    assert_eq!(rows(&plan), wanted);

    let items = vec![
        confirmed(ItemKind::Container, id("c")),
        confirmed(ItemKind::Volume, "data"),
    ];
    let report = engine.remove(&web(), items).await;
    assert_eq!(removed(&report), [id("c"), "data".to_owned()], "{report}");
}

#[tokio::test]
async fn a_container_of_the_target_that_stays_keeps_its_network() {
    // No engine refuses it: the container only never starts again. It never ran, so the
    // engine names the network and gives no ID.
    let label = json!({ "com.docker.compose.project": "shop" });
    let mut one = labelled(("c", "shop-web-1"), &[], &[], &label);
    one["State"] = json!("created");
    one["NetworkSettings"]["Networks"] = json!({ "front": { "NetworkID": "" } });
    let mut world = world();
    world["containers"] = json!([one]);
    world["networks"] = json!([network("7", "front", &label)]);
    let engine = World::of(&world, DOCKER).await;
    let shop = RemovalTarget::Project("shop".to_owned());
    let plan = engine.plan(&shop).await;
    assert!(plan
        .iter()
        .all(|one| one.offered || one.kind == ItemKind::Image));
    let items = vec![confirmed(ItemKind::Network, id("7"))];
    let report = engine.remove(&shop, items).await;
    assert_eq!(kept(&report), [(id("7").as_str(), "used-by")]);
    assert_eq!(report["kept"][0]["used_by"], json!(["shop-web-1"]));
    assert_eq!(engine.changes(), Vec::<String>::new());
}

#[tokio::test]
async fn the_api_takes_over_only_for_a_network_that_wslc_does_not_know() {
    let mut world = world();
    world["containers"] = json!([container("c", "web", &[], &[])]);
    world["containers"][0]["NetworkSettings"]["Networks"] = json!({});
    let shop = json!({ "com.docker.compose.project": "shop" });
    // `wslc` ends with a code for the network, and with none for the volume.
    world["networks"] = json!([network("7", "front", &shop)]);
    world["networks"][0]["Refuses"] = json!(true);
    world["volumes"] = json!([volume("data", &shop), volume(&id("a"), &anonymous())]);
    world["volumes"][0]["MadeByApi"] = json!(true);
    let engine = World::of(&world, WSL).await;
    let items = vec![
        confirmed(ItemKind::Network, id("7")),
        confirmed(ItemKind::Volume, "data"),
    ];
    let target = RemovalTarget::Project("shop".to_owned());
    let report = engine.remove(&target, items).await;
    let wanted = [(id("7"), "refused"), ("data".to_owned(), "refused")];
    let wanted = wanted.each_ref().map(|(id, why)| (id.as_str(), *why));
    assert_eq!(kept(&report), wanted);
    let asked = [
        format!("wslc network remove {}", id("7")),
        "wslc volume remove data".to_owned(),
    ];
    assert_eq!(engine.changes(), asked, "no call of the API");
}

#[tokio::test]
async fn a_volume_is_looked_at_again_before_a_later_stop_takes_it() {
    let (old, new) = ("2026-12-28T06:00:00Z", "2026-12-28T06:00:01Z");
    let shop = json!({ "com.docker.compose.project": "shop" });
    let mut helper = labelled(("d", "helper"), &[], &[], &shop);
    helper["Inspect"]["HostConfig"]["NetworkMode"] = json!(format!("container:{}", id("c")));
    let mut web = labelled(("c", "web"), &[&id("a")], &[], &shop);
    web["Inspect"]["HostConfig"]["AutoRemove"] = json!(true);
    let mut world = world();
    world["containers"] = json!([web, helper]);
    world["volumes"] = json!([volume(&id("a"), &anonymous())]);
    world["volumes"][0]["CreatedAt"] = json!(old);
    let target = RemovalTarget::Project("shop".to_owned());
    let mut volume = confirmed(ItemKind::Volume, id("a"));
    volume.created = Some(old.to_owned());
    let [web, helper] = ["c", "d"].map(|letter| confirmed(ItemKind::Container, id(letter)));
    let items = vec![web, helper, volume];

    let engine = World::of(&world, DOCKER).await;
    let report = engine.remove(&target, items.clone()).await;
    assert_eq!(removed(&report), [id("c"), id("d"), id("a")], "{report}");

    // Another volume has the name when the second round begins.
    world["volumes"][0]["CreatedAfterLists"] = json!([1, new]);
    let engine = World::of(&world, DOCKER).await;
    let report = engine.remove(&target, items).await;
    assert_eq!(removed(&report), [id("d")], "{report}");
    assert_eq!(kept(&report)[0], (id("c").as_str(), "changed"));
    assert_eq!(engine.changes().len(), 2, "{:?}", engine.changes());
}

#[tokio::test]
async fn a_container_that_cannot_be_read_is_named() {
    let late = container("d", "late", &[], &[]);
    let mut world = world();
    world["containers"] = json!([world["containers"][0], late]);
    let of_docker = format!("/containers/{}/json=500", id("d"));
    let of_podman = format!("/libpod/containers/{}/json=500", id("d"));
    for (kind, bad) in [(DOCKER, &of_docker), (EngineKind::Podman, &of_podman)] {
        let engine = World::of(&world, kind).await.with("--status", bad).await;
        let plan = engine.engine.removal_plan(kind, &web()).await;
        let error = plan.expect_err("nothing says what this one needs");
        assert_eq!(error.container(), Some("late"));
    }

    // It comes while the other one stops: the volume that it may use is kept.
    world["containers"][0]["OnStop"] = world["containers"][1].clone();
    world["containers"] = json!([world["containers"][0]]);
    let engine = World::of(&world, EngineKind::Podman).await;
    let engine = engine.with("--status", &of_docker).await;
    let items = vec![
        confirmed(ItemKind::Container, id("c")),
        confirmed(ItemKind::Volume, "data"),
    ];
    let report = engine.remove(&web(), items).await;
    let data = json!({ "kind": "volume", "id": "data", "why": "not-read", "used_by": ["late"] });
    assert_eq!(report["kept"], json!([data]), "{report}");
}
