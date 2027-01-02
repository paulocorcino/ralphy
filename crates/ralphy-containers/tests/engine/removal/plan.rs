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

    // Two containers of a project mount the volume, and one of them was given it.
    let label = json!({ "com.docker.compose.project": "shop" });
    let one = labelled(("c", "one"), &[&made], &[], &label);
    let other = labelled(("d", "other"), &[&made], &[&made], &label);
    world["containers"] = json!([one, other]);
    let shop = RemovalTarget::Project("shop".to_owned());
    let plan = World::of(&world, DOCKER).await.plan(&shop).await;
    assert_eq!(selected(&plan), Vec::<String>::new());
}

#[tokio::test]
async fn podman_selects_only_a_volume_that_it_made_for_the_container() {
    // When Podman made the container, and when the volume.
    let on_podman = |container: &str, volume: &str| {
        let mut world = world();
        world["containers"][0]["Libpod"] = json!({ "Created": container });
        world["volumes"][0]["Labels"] = json!({});
        world["volumes"][0]["Libpod"] = json!({ "Anonymous": true, "CreatedAt": volume });
        world
    };
    // Podman has no label, and its settings name every volume. It makes the container first.
    let a = id("a");
    let first = "2026-12-28T03:03:07.262654042-03:00";
    let then = "2026-12-28T06:03:07.282429673Z";
    let mut from = on_podman(first, then);
    from["containers"][0]["Inspect"]["HostConfig"]["VolumesFrom"] = json!(["gone"]);
    let rows = [
        (on_podman(first, then), true),
        (on_podman(then, first), false),
        (on_podman(first, "soon"), false),
        (from, false),
    ];
    for (mut world, is_selected) in rows {
        let plan = World::of(&world, PODMAN).await.plan(&web()).await;
        let volume = item(&plan, &a);
        assert_eq!((volume.offered, volume.selected), (true, is_selected));
        assert!(!item(&plan, "data").selected);

        // Its stop takes it, whoever gave it to the container: the plan says so.
        world["containers"][0]["Inspect"]["HostConfig"]["AutoRemove"] = json!(true);
        let plan = World::of(&world, PODMAN).await.plan(&web()).await;
        assert!(item(&plan, "web").offered);
        let volume = item(&plan, &a);
        assert_eq!((volume.offered, volume.selected), (false, is_selected));
        assert_eq!(volume.why, Some(KeptWhy::GoesWithContainer));
        assert_eq!(volume.goes_with, Some(id("c")));
    }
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

#[tokio::test]
async fn a_container_that_comes_while_the_histories_are_read_keeps_its_image() {
    let mut world = world();
    world["containers"] = json!([]);
    let target = RemovalTarget::Image(id("1"));
    let plan = World::of(&world, DOCKER).await.plan(&target).await;
    assert!(item(&plan, "app:1").offered);
    world["images"][0]["OnHistory"] = container("d", "late", &[], &[]);
    let plan = World::of(&world, DOCKER).await.plan(&target).await;
    let image = item(&plan, "app:1");
    assert_eq!((image.offered, image.why), (false, Some(KeptWhy::UsedBy)));
    assert_eq!(image.used_by, ["late"]);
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
    // A second image on the parent keeps it.
    let second = image("4", &["other:1"], "2");
    world["images"] = json!([world["images"][0], world["images"][1], second]);
    let plan = World::of(&world, PODMAN).await.plan(&target).await;
    assert_eq!(
        rows(&plan),
        [(ItemKind::Image, "app:1", true, true, NOTHING)]
    );
}

#[tokio::test]
async fn the_infra_container_of_a_pod_is_not_offered() {
    let mut world = world();
    world["containers"][0]["Libpod"] = json!({ "IsInfra": true });
    let plan = World::of(&world, PODMAN).await.plan(&web()).await;
    assert_eq!(rows(&plan)[0].4, Some(KeptWhy::PodInfra));
}

#[tokio::test]
async fn a_container_that_another_one_needs_is_not_offered() {
    let c = id("c");
    let label = json!({ "com.docker.compose.project": "shop" });
    let of = |setting: &str, value: &str| {
        let mut helper = labelled(("d", "helper"), &[], &[], &label);
        helper["Inspect"]["HostConfig"][setting] = json!(value);
        helper
    };
    let by_id = format!("container:{c}");
    // Podman names those of `--requires` and of each namespace only in its own API.
    let mut required = of("NetworkMode", "bridge");
    required["Libpod"] = json!({ "Dependencies": [c] });
    let every = [DOCKER, PODMAN, EngineKind::WslContainers];
    let needing = [
        of("NetworkMode", &by_id),
        of("NetworkMode", "container:web"),
        of("NetworkMode", &format!("container:{}", "c".repeat(12))),
        of("PidMode", &by_id),
        of("IpcMode", &by_id),
        of("UTSMode", &by_id),
        of("UsernsMode", &by_id),
    ];
    let mut cases: Vec<(EngineKind, &Value, bool)> = Vec::new();
    for kind in every {
        cases.extend(needing.iter().map(|helper| (kind, helper, true)));
    }
    let another = of("NetworkMode", &format!("container:{}", id("e")));
    cases.extend([(PODMAN, &required, true), (DOCKER, &another, false)]);
    for (kind, helper, is_needed) in cases {
        let mut world = world();
        world["containers"][0]["Labels"] = label.clone();
        world["containers"] = json!([world["containers"][0], helper]);
        let engine = World::of(&world, kind).await;
        let plan = engine.plan(&web()).await;
        let one = item(&plan, "web");
        let wanted = is_needed.then_some(KeptWhy::NeededBy);
        assert_eq!(
            (one.offered, one.why),
            (!is_needed, wanted),
            "{kind:?} {helper}"
        );
        let by: &[&str] = if is_needed { &["helper"] } else { &[] };
        assert_eq!(one.used_by, by);
        // Those that go together do not hold back each other.
        let shop = RemovalTarget::Project("shop".to_owned());
        let plan = engine.plan(&shop).await;
        assert!(item(&plan, "web").offered && item(&plan, "helper").offered);
    }
}

#[tokio::test]
async fn no_plan_has_a_network_that_the_engine_made_for_itself() {
    let windows = EngineKind::DockerWindows;
    for (kind, name, is_there) in [
        (DOCKER, "bridge", false),
        (DOCKER, "podman", true),
        (PODMAN, "podman", false),
        (PODMAN, "bridge", true),
        (windows, "nat", false),
        (windows, "bridge", true),
    ] {
        let mut world = world();
        let mut one = network("7", name, &json!({}));
        one["Driver"] = json!(if kind == windows { "nat" } else { "bridge" });
        world["networks"] = json!([one]);
        let plan = World::of(&world, kind).await.plan(&web()).await;
        let found = plan.iter().any(|one| one.kind == ItemKind::Network);
        assert_eq!(found, is_there, "{kind:?} {name}");
    }
}

#[tokio::test]
async fn a_project_of_two_folders_says_so() {
    let of = |letter: &str, folder: &str| {
        let label = json!({
            "com.docker.compose.project": "shop",
            "com.docker.compose.project.working_dir": folder,
        });
        labelled((letter, letter), &[], &[], &label)
    };
    let shop = RemovalTarget::Project("shop".to_owned());
    for (folder, several) in [("/a/shop", false), ("/b/shop", true)] {
        let mut world = world();
        world["containers"] = json!([of("c", "/a/shop"), of("d", folder)]);
        let plan = World::of(&world, DOCKER).await.whole_plan(&shop).await;
        assert_eq!(plan.several_folders, several, "{folder}");
        assert_eq!(json!(plan).get("several_folders").is_some(), several);
    }
}
