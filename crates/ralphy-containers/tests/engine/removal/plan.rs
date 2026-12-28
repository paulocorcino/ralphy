//! What a plan lists, what it selects and what it keeps.

use ralphy_containers::{EngineKind, ItemKind, KeptWhy, RemovalItem, RemovalTarget};
use serde_json::{json, Value};

use super::{anonymous, container, id, image, labelled, network, rows, volume, web, world, World};

const DOCKER: EngineKind = EngineKind::DockerLinux;
const PODMAN: EngineKind = EngineKind::Podman;

const NOTHING: Option<KeptWhy> = None;

fn item<'a>(plan: &'a [RemovalItem], name: &str) -> &'a RemovalItem {
    let found = plan.iter().find(|one| one.name == name);
    found.expect("the plan has it")
}

/// The container `d`, which is stopped.
fn stopped(name: &str, mounts: &[&str], given: &[&str]) -> Value {
    let mut one = container("d", name, mounts, given);
    if let Some(state) = one.get_mut("State") {
        *state = json!("exited");
    }
    one
}

#[tokio::test]
async fn a_removal_plan_lists_exactly_what_goes() {
    let mut world = world();
    let networks = &mut world["containers"][0]["NetworkSettings"]["Networks"];
    networks["bridge"] = json!({ "NetworkID": id("8") });
    let a = id("a");
    let web_goes = (ItemKind::Container, "web", true, true, NOTHING);
    {
        let engine = World::of(&world, DOCKER).await;
        let plan = engine.plan(&web()).await;
        // Nothing of `bridge`, which no engine removes.
        let wanted = [
            web_goes,
            (ItemKind::Network, "shop", true, false, NOTHING),
            (ItemKind::Volume, a.as_str(), true, true, NOTHING),
            (ItemKind::Volume, "data", true, false, NOTHING),
            (ItemKind::Image, "app:1", true, false, NOTHING),
        ];
        assert_eq!(rows(&plan), wanted);
        let written = json!(item(&plan, "app:1"));
        let image = json!({
            "kind": "image", "id": id("1"), "name": "app:1", "size": 100,
            "offered": true, "selected": false, "tags": ["app:1"],
        });
        assert_eq!(written, image);
        assert_eq!(engine.changes(), Vec::<String>::new());

        let gone = engine.plan(&RemovalTarget::Container(id("e"))).await;
        assert_eq!(gone, []);
    }

    // Another container, which is stopped, uses all of it.
    let other = stopped("restore", &[&a, "data"], &["data"]);
    world["containers"] = json!([world["containers"][0], other]);
    let engine = World::of(&world, DOCKER).await;
    let plan = engine.plan(&web()).await;
    let used = Some(KeptWhy::UsedBy);
    let wanted = [
        web_goes,
        (ItemKind::Network, "shop", false, false, used),
        (ItemKind::Volume, a.as_str(), false, false, used),
        (ItemKind::Volume, "data", false, false, used),
        (ItemKind::Image, "app:1", false, false, used),
    ];
    assert_eq!(rows(&plan), wanted);
    assert!(plan.iter().skip(1).all(|one| one.used_by == ["restore"]));
}

#[tokio::test]
async fn a_named_volume_is_never_selected() {
    let (made, own, unnamed) = (id("a"), id("b"), id("e"));
    // The engine puts its label also on a volume that `volume create` made with no name.
    let volumes = json!([
        volume(&made, &anonymous()),
        volume(&own, &json!({})),
        volume(&unnamed, &anonymous()),
        volume("data", &json!({})),
        volume("odd", &json!({})),
    ]);
    let mounts = [&made, &own, &unnamed, "data", "odd"];
    let selected = |plan: &[RemovalItem]| -> Vec<String> {
        let volumes = plan.iter().filter(|one| one.kind == ItemKind::Volume);
        let selected = volumes.filter(|one| one.selected);
        selected.map(|one| one.name.clone()).collect()
    };
    let mut world = world();
    world["volumes"] = volumes;
    let given = [&own, &unnamed, "data"];
    world["containers"] = json!([container("c", "web", &mounts, &given)]);
    let plan = World::of(&world, DOCKER).await.plan(&web()).await;
    assert_eq!(selected(&plan), [made.as_str()]);
    assert!(plan.iter().all(|one| one.offered), "{plan:?}");

    // `wslc` writes them as mounts and not as binds.
    let host = &mut world["containers"][0]["Inspect"]["HostConfig"];
    host["Binds"] = Value::Null;
    host["Mounts"] = given.map(|name| json!({ "Source": name })).into();
    let plan = World::of(&world, EngineKind::WslContainers).await;
    assert_eq!(selected(&plan.plan(&web()).await), [made.as_str()]);

    // The volumes of another container: its settings said which are named.
    let mut from = world.clone();
    from["containers"][0]["Inspect"]["HostConfig"]["VolumesFrom"] = json!(["gone"]);
    let plan = World::of(&from, DOCKER).await.plan(&web()).await;
    assert_eq!(selected(&plan), Vec::<String>::new());

    // Podman has no label, and its settings name every volume: its own API says it.
    world["volumes"][0]["Labels"] = json!({});
    world["volumes"][0]["Libpod"] = json!({ "Anonymous": true });
    let plan = World::of(&world, PODMAN).await.plan(&web()).await;
    assert_eq!(selected(&plan), [made.as_str()]);
}

#[tokio::test]
async fn an_image_in_use_is_refused_with_its_containers() {
    let mut world = world();
    let target = RemovalTarget::Image(id("1"));
    world["containers"] = json!([
        container("c", "web", &[], &[]),
        stopped("restore", &[], &[]),
    ]);
    let plan = World::of(&world, DOCKER).await.plan(&target).await;
    let used = Some(KeptWhy::UsedBy);
    assert_eq!(
        rows(&plan),
        [(ItemKind::Image, "app:1", false, false, used)]
    );
    assert_eq!(item(&plan, "app:1").used_by, ["restore", "web"]);

    // Each tag that goes is shown.
    world["containers"] = json!([]);
    world["images"] = json!([
        image("1", &["b:1", "a:1"], "2"),
        image("2", &["base:1"], "")
    ]);
    let engine = World::of(&world, DOCKER).await;
    let plan = engine.plan(&target).await;
    assert_eq!(rows(&plan), [(ItemKind::Image, "a:1", true, true, NOTHING)]);
    assert_eq!(item(&plan, "a:1").tags, ["a:1", "b:1"]);
    let base = engine.plan(&RemovalTarget::Image(id("2"))).await;
    let built = Some(KeptWhy::BuiltOn);
    assert_eq!(
        rows(&base),
        [(ItemKind::Image, "base:1", false, false, built)]
    );
    assert_eq!(item(&base, "base:1").used_by, ["a:1"]);

    // A name that no call may hold, and one by digest that no tag shows.
    let digest = |name: &str| format!("{name}@sha256:{}", id("f"));
    for (tags, digests, why) in [
        (vec!["--force"], vec![], KeptWhy::OddName),
        (
            vec!["a:1"],
            vec![digest("a"), digest("other")],
            KeptWhy::OtherNames,
        ),
    ] {
        world["images"] = json!([image("1", &tags, "")]);
        world["images"][0]["RepoDigests"] = json!(digests);
        let plan = World::of(&world, DOCKER).await.plan(&target).await;
        assert_eq!(
            rows(&plan),
            [(ItemKind::Image, tags[0], false, false, Some(why))]
        );
    }
}

/// The world with the containers of the project `shop`, and what only looks like them.
pub(super) fn project() -> Value {
    let label = |name: &str| json!({ "com.docker.compose.project": name });
    let mounts = [&id("a"), "shop_data"];
    let web = labelled(("c", "shop-web-1"), &mounts, &["shop_data"], &label("shop"));
    let other = labelled(("d", "shop-web-2"), &[], &[], &label("shop-web"));
    json!({
        "containers": [web, other],
        "images": [image("1", &["app:1"], "")],
        "volumes": [
            volume(&id("a"), &anonymous()),
            volume("shop_data", &label("shop")),
            volume("shop_old", &label("shop")),
            volume("shop_other", &label("Shop")),
        ],
        "networks": [
            network("5", "shop_default", &label("shop")),
            network("6", "shop_front", &label("shop-web")),
            network("7", "shop", &json!({})),
        ],
    })
}

#[tokio::test]
async fn a_compose_project_is_removed_by_its_labels() {
    let mut world = project();
    let other = &mut world["containers"][1];
    other["NetworkSettings"]["Networks"] = json!({ "own": { "NetworkID": id("6") } });
    other["ImageID"] = json!(id("2"));
    let engine = World::of(&world, DOCKER).await;
    let target = RemovalTarget::Project("shop".to_owned());
    let plan = engine.plan(&target).await;
    let a = id("a");
    let wanted = [
        (ItemKind::Container, "shop-web-1", true, true, NOTHING),
        (ItemKind::Network, "shop_default", true, true, NOTHING),
        (ItemKind::Volume, a.as_str(), true, true, NOTHING),
        (ItemKind::Volume, "shop_data", true, false, NOTHING),
        (ItemKind::Volume, "shop_old", true, false, NOTHING),
        (ItemKind::Image, "app:1", true, false, NOTHING),
    ];
    assert_eq!(rows(&plan), wanted);

    let items = plan.iter().filter(|one| one.selected);
    let items = items.map(|one| super::confirmed(one.kind, one.id.clone()));
    let report = engine.remove(&target, items.collect()).await;
    let removed = report["removed"].as_array().expect("a list");
    assert_eq!(removed.len(), 3, "{report}");
    assert_eq!(report["kept"], json!([]));
    let left = [
        "/shop-web-2",
        "shop_front",
        "shop",
        "shop_data",
        "shop_old",
        "shop_other",
    ];
    assert_eq!(engine.left(), left);
}

#[tokio::test]
async fn a_plan_shows_what_the_engine_takes_along() {
    // A container made with `--rm` takes its own volumes at the stop.
    let mut world = world();
    let host = &mut world["containers"][0]["Inspect"]["HostConfig"];
    host["AutoRemove"] = json!(true);
    let plan = World::of(&world, DOCKER).await.plan(&web()).await;
    let a = id("a");
    let goes = Some(KeptWhy::GoesWithContainer);
    let volumes: Vec<_> = rows(&plan)
        .into_iter()
        .filter(|row| row.0 == ItemKind::Volume)
        .collect();
    let wanted = [
        (ItemKind::Volume, a.as_str(), false, true, goes),
        (ItemKind::Volume, "data", true, false, NOTHING),
    ];
    assert_eq!(volumes, wanted);
    assert_eq!(item(&plan, &a).goes_with, Some(id("c")));

    // One that does not run keeps them.
    let mut created = world.clone();
    created["containers"][0]["State"] = json!("created");
    let plan = World::of(&created, DOCKER).await.plan(&web()).await;
    assert!(item(&plan, &a).offered);

    // With no word about who made a volume, the container stays.
    let host = &mut world["containers"][0]["Inspect"]["HostConfig"];
    host["VolumesFrom"] = json!(["gone"]);
    let plan = World::of(&world, DOCKER).await.plan(&web()).await;
    assert_eq!(item(&plan, "web").why, Some(KeptWhy::VolumesUnknown));

    // Podman takes the untagged parents of an image, and no other one.
    world["containers"] = json!([]);
    world["images"] = json!([
        image("1", &["app:1"], "2"),
        image("2", &[], "3"),
        image("3", &["base:1"], ""),
    ]);
    let target = RemovalTarget::Image(id("1"));
    let plan = World::of(&world, PODMAN).await.plan(&target).await;
    let parent = (false, true, Some(KeptWhy::GoesWithImage));
    let short = "2".repeat(12);
    let wanted = [
        (ItemKind::Image, "app:1", true, true, NOTHING),
        (
            ItemKind::Image,
            short.as_str(),
            parent.0,
            parent.1,
            parent.2,
        ),
    ];
    assert_eq!(rows(&plan), wanted);
    let plan = World::of(&world, DOCKER).await.plan(&target).await;
    assert_eq!(plan.len(), 1, "Docker is told to keep them");
}

#[tokio::test]
async fn a_container_that_podman_keeps_is_not_offered() {
    let mut world = world();
    let mut infra = container("e", "pod-infra", &[], &[]);
    infra["Libpod"] = json!({ "IsInfra": true });
    let mut helper = container("d", "helper", &[], &[]);
    helper["Inspect"]["HostConfig"]["NetworkMode"] = json!(format!("container:{}", id("c")));
    let web_of = &mut world["containers"][0]["Inspect"]["HostConfig"];
    web_of["NetworkMode"] = json!(format!("container:{}", id("e")));
    world["containers"] = json!([world["containers"][0], helper, infra]);
    let engine = World::of(&world, PODMAN).await;
    let plan = engine.plan(&web()).await;
    let first = plan.first().expect("the container");
    assert_eq!((first.offered, first.why), (false, Some(KeptWhy::NeededBy)));
    assert_eq!(first.used_by, ["helper"]);
    let plan = engine.plan(&RemovalTarget::Container(id("e"))).await;
    assert_eq!(rows(&plan)[0].4, Some(KeptWhy::PodInfra));
    // Docker lets such a container go.
    let plan = World::of(&world, DOCKER).await.plan(&web()).await;
    assert!(plan.first().is_some_and(|one| one.offered));
}
