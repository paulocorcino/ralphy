//! The images, the volumes and the networks of an engine, and what uses them.

use ralphy_containers::{Engine, EngineKind, Limits, ObjectKind, Objects, UsingContainer};
use serde_json::{json, Value};

use crate::Fake;

const DOCKER: EngineKind = EngineKind::DockerLinux;

fn of(letter: &str) -> String {
    letter.repeat(64)
}

/// The fake with its engine. Its folder lives as long as it does: a new tunnel
/// writes there.
async fn connected() -> (Fake, Engine) {
    let fake = Fake::new("objects", "1.44");
    let engine = fake.connect(&Limits::default()).await;
    let engine = engine.expect("it connects");
    (fake, engine)
}

async fn objects(engine: &Engine, kind: EngineKind, what: ObjectKind) -> Value {
    let (objects, more) = engine.objects(kind, what).await.expect("the fake has them");

    assert_eq!(more, 0);
    let is_of_kind = match objects {
        Objects::Images(_) => what == ObjectKind::Images,
        Objects::Volumes(_) => what == ObjectKind::Volumes,
        Objects::Networks(_) => what == ObjectKind::Networks,
    };
    assert!(is_of_kind, "{objects:?}");
    let mut written = json!(objects);
    let field = written.as_object_mut().expect("the kind names a field");
    let field = std::mem::take(field).into_iter().next();
    field.expect("one field").1
}

async fn detail(engine: &Engine, what: ObjectKind, id: &str) -> Value {
    let detail = engine.object_detail(DOCKER, what, id).await;
    let (detail, _) = detail.expect("the fake has the object");
    let mut written = json!(detail);
    let field = written.as_object_mut().expect("the kind names a field");
    let field = std::mem::take(field).into_iter().next();
    field.expect("one field").1
}

/// The `name` of each item of the list `list`.
fn names(list: &Value) -> Vec<&str> {
    let items = list.as_array().expect("a list");
    items
        .iter()
        .filter_map(|item| item["name"].as_str())
        .collect()
}

fn row<'a>(list: &'a Value, field: &str, value: &str) -> &'a Value {
    let items = list.as_array().expect("a list");
    let found = items.iter().find(|item| item[field] == value);
    found.expect("the list has the row")
}

#[tokio::test]
async fn an_image_names_what_uses_it() {
    let (_fake, engine) = connected().await;
    let images = objects(&engine, DOCKER, ObjectKind::Images).await;

    let postgres = row(&images, "id", &of("1"));
    assert_eq!(names(&postgres["containers"]), ["restore", "shop-db-1"]);
    assert_eq!(postgres["images"], json!([]), "{images}");
    let node = row(&images, "id", &of("5"));
    assert_eq!(node["containers"], json!([]), "{images}");
    let built = json!([{ "id": of("2"), "name": "shop-api:dev" }]);
    assert_eq!(node["images"], built, "{images}");
    // Podman writes the image ID of a container with no prefix.
    let keycloak = row(&images, "id", &of("3"));
    assert_eq!(names(&keycloak["containers"]), ["keycloak"]);
    let dangling = row(&images, "id", &of("4"));
    assert_eq!(dangling["tags"], json!([]));
    assert_eq!(dangling["containers"], json!([]));

    let api = detail(&engine, ObjectKind::Images, &of("2")).await;
    assert_eq!(names(&api["containers"]), ["shop-api-1"], "{api}");
    // The layers are those of the origin of a container, with its marks.
    assert_eq!(api["layers"][0]["text"], r#"CMD ["node", •••]"#);
    assert_eq!(api["compose"]["service"], "api", "{api}");
    let base = detail(&engine, ObjectKind::Images, &of("5")).await;
    assert_eq!(base["images"], built, "{base}");
}

#[tokio::test]
async fn a_volume_has_no_size_until_it_is_measured() {
    let (fake, engine) = connected().await;
    let volumes = objects(&engine, DOCKER, ObjectKind::Volumes).await;
    assert_eq!(row(&volumes, "name", "shop_data")["size"], Value::Null);
    let asked = fake.requests();
    assert!(
        !asked.iter().any(|line| line.contains("/system/df")),
        "{asked:?}"
    );

    let wanted = [("shop_data", 1_400_000_000), ("kc-data", 310_000_000)];
    // The second answer of the fake has the form of API 1.52.
    for _form in 0..2 {
        let sizes = engine.volume_sizes().await.expect("the fake measures");
        let sizes: Vec<_> = sizes.iter().map(|one| (&*one.name, one.size)).collect();
        assert_eq!(sizes, wanted, "one that was not measured has no size");
    }
    let asked = "GET /v1.44/system/df?type=volume&verbose=true";
    assert_eq!(fake.count(asked), 2, "{:?}", fake.requests());
}

#[tokio::test]
async fn object_labels_and_options_are_marked() {
    let (_fake, engine) = connected().await;
    let masked = json!({ "masked": true });
    let entry = |key: &str| json!({ "key": key, "value": masked });

    let volume = detail(&engine, ObjectKind::Volumes, "kc-data").await;
    let options = json!([entry("device"), entry("o"), entry("type")]);
    assert_eq!(volume["options"], options, "{volume}");
    assert_eq!(volume["labels"], json!([entry("owner")]), "{volume}");

    let shop = detail(&engine, ObjectKind::Volumes, "shop_data").await;
    let compose = json!({ "project": "shop", "service": null });
    assert_eq!(shop["compose"], compose, "{shop}");
    let own = "/var/lib/docker/volumes/shop_data/_data";
    assert_eq!(shop["mount_point"], own, "{shop}");
    // A folder that is not the volume's own is a mount source.
    let elsewhere = detail(&engine, ObjectKind::Volumes, &of("e")).await;
    assert_eq!(elsewhere["mount_point"], Value::Null, "{elsewhere}");

    let image = detail(&engine, ObjectKind::Images, &of("2")).await;
    let network = detail(&engine, ObjectKind::Networks, &of("7")).await;
    let mut answers = vec![volume, shop, elsewhere, image, network];
    for what in [
        ObjectKind::Images,
        ObjectKind::Volumes,
        ObjectKind::Networks,
    ] {
        answers.push(objects(&engine, DOCKER, what).await);
    }
    for answer in answers {
        assert!(!answer.to_string().contains("forbidden"), "{answer}");
    }
}

#[tokio::test]
async fn a_network_gives_each_containers_address() {
    let (_fake, engine) = connected().await;
    let networks = objects(&engine, DOCKER, ObjectKind::Networks).await;
    let shop = row(&networks, "name", "shop_default");
    assert_eq!(shop["subnets"], json!(["172.20.0.0/16"]));
    let members = ["restore", "shop-api-1", "shop-db-1"];
    assert_eq!(names(&shop["containers"]), members, "{networks}");
    // Podman names the network of a container, and gives no ID of it.
    let lab = row(&networks, "name", "lab");
    assert_eq!(names(&lab["containers"]), ["keycloak"], "{networks}");
    assert_eq!(row(&networks, "name", "host")["containers"], json!([]));

    let shop = detail(&engine, ObjectKind::Networks, &of("7")).await;
    assert_eq!(shop["gateway"], "172.20.0.1", "{shop}");
    let said = |name: &str| {
        let one = row(&shop["containers"], "name", name);
        json!([one["address"], one["aliases"], one["ports"][0]["public"]])
    };
    assert_eq!(
        said("shop-db-1"),
        json!(["172.20.0.2", ["db", "shop-db-1"], 15432])
    );
    assert_eq!(said("shop-api-1"), json!(["172.20.0.3", ["api"], null]));
    assert_eq!(said("restore"), json!([null, [], null]), "it does not run");
}

#[tokio::test]
async fn a_volume_of_podman_is_used_by_what_its_inspect_mounts() {
    let (fake, engine) = connected().await;
    let volumes = objects(&engine, EngineKind::Podman, ObjectKind::Volumes).await;
    let users = &row(&volumes, "name", "kc-data")["containers"];
    assert_eq!(names(users), ["keycloak"], "{volumes}");
    let asked = |letter: &str| format!("GET /v1.44/containers/{}/json", of(letter));
    assert_eq!(fake.count(&asked("d")), 1);
    assert_eq!(fake.count(&asked("a")), 0, "its mounts are in the list");

    let shop = detail(&engine, ObjectKind::Volumes, "shop_data").await;
    let mounts = shop["containers"].as_array().expect("a list");
    let said: Vec<_> = mounts
        .iter()
        .map(|one| json!([one["name"], one["destination"], one["read_only"]]))
        .collect();
    let wanted = [
        json!(["restore", "/restore", true]),
        json!(["shop-db-1", "/var/lib/postgresql/data", false]),
    ];
    assert_eq!(said, wanted, "{shop}");
}

#[tokio::test]
async fn a_volume_of_wsl_containers_has_the_driver_that_wslc_names() {
    let (_fake, engine) = connected().await;
    let drivers = async |kind| {
        let volumes = objects(&engine, kind, ObjectKind::Volumes).await;
        let driver = |name: &str| row(&volumes, "name", name)["driver"].clone();
        [driver("shop_data"), driver(&of("e"))]
    };
    let wsl = drivers(EngineKind::WslContainers).await;
    assert_eq!(wsl, [json!("guest"), json!("vhd")]);
    assert_eq!(drivers(DOCKER).await, [json!("local"), json!("local")]);
}

#[tokio::test]
async fn the_objects_over_the_limit_are_counted() {
    let limits = Limits {
        objects: 2,
        ..Limits::default()
    };
    let fake = Fake::new("objects", "1.44");
    let engine = fake.connect(&limits).await;
    let engine = engine.expect("it connects");
    let images = engine.objects(DOCKER, ObjectKind::Images).await;
    let (Objects::Images(images), more) = images.expect("the fake has them") else {
        panic!("the images were asked for");
    };
    assert_eq!((images.len(), more), (2, 3));
    let users: Vec<&UsingContainer> = images.iter().flat_map(|one| &one.containers).collect();
    assert_eq!(users.len(), 3, "{users:?}");
}
