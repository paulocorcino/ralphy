//! The plan of a removal, and the removal, on the engine that has a world.

use ralphy_containers::{ConfirmedItem, Engine, EngineKind, ItemKind, KeptWhy, Limits};
use ralphy_containers::{RemovalItem, RemovalPlan, RemovalProgress, RemovalTarget};
use serde_json::{json, Value};

use crate::Fake;

mod found;
mod kept;
mod known;
mod plan;
mod reads;
mod run;

/// The ID made of `letter`.
fn id(letter: &str) -> String {
    letter.repeat(64)
}

/// The container with the ID `letter`, which runs and uses the volumes `mounts` and the
/// networks `networks`. The volumes in `given` are in its settings.
fn container(letter: &str, name: &str, mounts: &[&str], given: &[&str]) -> Value {
    labelled((letter, name), mounts, given, &json!({}))
}

fn labelled(
    (letter, name): (&str, &str),
    mounts: &[&str],
    given: &[&str],
    labels: &Value,
) -> Value {
    let mounts = mounts.iter();
    let mounts = mounts.map(|name| json!({ "Type": "volume", "Name": name }));
    let binds: Vec<String> = given.iter().map(|name| format!("{name}:/data")).collect();
    json!({
        "Id": id(letter),
        "Names": [format!("/{name}")],
        "Image": "app:1",
        "ImageID": format!("sha256:{}", id("1")),
        "State": "running",
        "Status": "Up 2 hours",
        "Labels": labels,
        "Mounts": mounts.collect::<Vec<_>>(),
        "NetworkSettings": { "Networks": { "shop": { "NetworkID": id("7") } } },
        "Inspect": {
            "Config": { "StopTimeout": 1, "Labels": crate::operations::label(0) },
            "HostConfig": { "AutoRemove": false, "Binds": binds },
        },
    })
}

fn volume(name: &str, labels: &Value) -> Value {
    json!({
        "Name": name, "Driver": "local", "Mountpoint": "/m", "Scope": "local",
        "Labels": labels, "Options": null,
    })
}

fn network(letter: &str, name: &str, labels: &Value) -> Value {
    json!({ "Id": id(letter), "Name": name, "Driver": "bridge", "Labels": labels })
}

fn image(letter: &str, tags: &[&str], parent: &str) -> Value {
    let parent = if parent.is_empty() {
        String::new()
    } else {
        format!("sha256:{}", id(parent))
    };
    json!({
        "Id": format!("sha256:{}", id(letter)),
        "ParentId": parent,
        "RepoTags": tags,
        "RepoDigests": [],
        "Created": 1, "Size": 100, "SharedSize": -1, "Containers": -1, "Labels": null,
    })
}

/// The label of a volume that the engine made itself.
fn anonymous() -> Value {
    json!({ "com.docker.volume.anonymous": "" })
}

/// One container `web` with the anonymous volume `aaa…` and the named volume `data`, on
/// the network `shop`, from the image `app:1`.
fn world() -> Value {
    json!({
        "containers": [container("c", "web", &[&id("a"), "data"], &["data"])],
        "images": [image("1", &["app:1"], "")],
        "volumes": [volume(&id("a"), &anonymous()), volume("data", &json!({}))],
        "networks": [
            network("7", "shop", &json!({})),
            network("8", "bridge", &json!({})),
        ],
    })
}

/// An engine with a world, which answers as one of its kind.
struct World {
    fake: Fake,
    engine: Engine,
    kind: EngineKind,
    limits: Limits,
}

impl World {
    async fn of(world: &Value, kind: EngineKind) -> Self {
        Self::within(world, kind, &Limits::default()).await
    }

    async fn within(world: &Value, kind: EngineKind, limits: &Limits) -> Self {
        let api = if kind == EngineKind::Podman {
            "1.40"
        } else {
            "1.44"
        };
        let fake = Fake::new("docker", api);
        let file = fake.temp.path().join("world.json");
        std::fs::write(&file, world.to_string()).expect("the world is written");
        let fake = fake.with("--world", file.to_str().expect("a temp path is text"));
        let engine = fake.connect(limits).await.expect("it connects");
        let limits = *limits;
        Self {
            fake,
            engine,
            kind,
            limits,
        }
    }

    /// The same engine whose fake has one more option.
    async fn with(self, flag: &str, value: &str) -> Self {
        let fake = self.fake.with(flag, value);
        let engine = fake.connect(&self.limits).await.expect("it connects");
        Self {
            fake,
            engine,
            ..self
        }
    }

    async fn whole_plan(&self, target: &RemovalTarget) -> RemovalPlan {
        let plan = self.engine.removal_plan(self.kind, target).await;
        plan.expect("the engine is read")
    }

    async fn plan(&self, target: &RemovalTarget) -> Vec<RemovalItem> {
        self.whole_plan(target).await.items
    }

    /// Removes `items`, and gives the report as the reply has it.
    async fn remove(&self, target: &RemovalTarget, items: Vec<ConfirmedItem>) -> Value {
        self.remove_until(target, items, &|| false).await
    }

    /// The same by a process that `is_ending` at some time.
    async fn remove_until(
        &self,
        target: &RemovalTarget,
        items: Vec<ConfirmedItem>,
        is_ending: ralphy_containers::IsEnding<'_>,
    ) -> Value {
        let progress = RemovalProgress::of(items);
        let program = self.fake.command();
        let on = (self.kind, Some(&program));
        let done = self.engine.remove(
            on,
            target,
            &progress,
            (self.limits.longest_operation, is_ending),
        );
        let done = done.await;
        assert_eq!(done, Ok(()));
        json!(progress.report(is_ending()))
    }

    /// The names or the IDs that the engine has now, without those of the images.
    fn left(&self) -> Vec<String> {
        let world = std::fs::read_to_string(self.fake.temp.path().join("world.json"));
        let world: Value = serde_json::from_str(&world.expect("the world")).expect("JSON");
        ["containers", "networks", "volumes"]
            .iter()
            .filter_map(|list| world.get(list)?.as_array().cloned())
            .flatten()
            .filter_map(|one| {
                Some(
                    one.pointer("/Name")
                        .or(one.pointer("/Names/0"))?
                        .as_str()?
                        .into(),
                )
            })
            .filter(|name: &String| name != "bridge")
            .collect()
    }

    /// The requests that change something.
    fn changes(&self) -> Vec<String> {
        let mut lines = self.fake.log();
        lines.retain(|line| {
            ["DELETE ", "POST ", "wslc "]
                .iter()
                .any(|word| line.starts_with(word))
        });
        lines
    }
}

fn web() -> RemovalTarget {
    RemovalTarget::Container(id("c"))
}

fn confirmed(kind: ItemKind, id: impl Into<String>) -> ConfirmedItem {
    ConfirmedItem {
        kind,
        id: id.into(),
        tags: Vec::new(),
        created: None,
    }
}

fn confirmed_image(letter: &str, tags: &[&str]) -> ConfirmedItem {
    ConfirmedItem {
        tags: tags.iter().map(|&tag| tag.to_owned()).collect(),
        ..confirmed(ItemKind::Image, id(letter))
    }
}

/// A plan as rows: the kind, the name, offered, selected and why.
type Row<'a> = (ItemKind, &'a str, bool, bool, Option<KeptWhy>);

fn rows(plan: &[RemovalItem]) -> Vec<Row<'_>> {
    let row = |one: &RemovalItem| (one.kind, one.offered, one.selected, one.why);
    let rows = plan.iter().map(|one| (one.name.as_str(), row(one)));
    rows.map(|(name, (kind, offered, selected, why))| (kind, name, offered, selected, why))
        .collect()
}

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
