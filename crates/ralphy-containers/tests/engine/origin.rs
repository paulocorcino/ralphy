//! Where a container comes from, what it reaches, and its values.

use std::path::Path;

use ralphy_containers::{EngineKind, Limits};
use serde_json::{json, Value};

use crate::Fake;

const HISTORY: &str = "images_0a91_history.json";
const MARK: &str = "\u{2022}\u{2022}\u{2022}";

fn folder() -> std::path::PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/fixtures/origin")
}

fn container() -> String {
    format!("containers_{}_json.json", "a".repeat(64))
}

fn fixture(name: &str) -> Value {
    let text = std::fs::read_to_string(folder().join(name)).expect("the fixture reads");
    serde_json::from_str(&text).expect("the fixture is JSON")
}

/// The engine of the fixture, where `changed` files have another content, or none.
fn engine(changed: &[(&str, Option<Value>)]) -> (Fake, tempfile::TempDir) {
    let copy = tempfile::tempdir().expect("this test needs a temp dir");
    for file in std::fs::read_dir(folder()).expect("the fixture reads") {
        let file = file.expect("the fixture reads");
        std::fs::copy(file.path(), copy.path().join(file.file_name())).expect("it is copied");
    }
    for (name, content) in changed {
        let file = copy.path().join(name);
        match content {
            Some(content) => std::fs::write(file, content.to_string()),
            None => std::fs::remove_file(file),
        }
        .expect("the fixture is changed");
    }
    (Fake::serving(copy.path(), "1.44"), copy)
}

async fn origin(changed: &[(&str, Option<Value>)]) -> Value {
    let (fake, _files) = engine(changed);
    let engine = fake.connect(&Limits::default()).await.expect("it connects");
    let read = engine
        .origin(EngineKind::DockerLinux, &"a".repeat(64))
        .await;
    let (origin, paths) = read.expect("the fake has the container");
    let answer = json!(origin);
    for shown in [answer.to_string(), format!("{origin:?} {paths:?}")] {
        assert!(!shown.contains("forbidden"), "{shown}");
    }
    answer
}

/// The lines of a Dockerfile whose layers were made by `newest_first`.
async fn lines_of(newest_first: &[&str]) -> Vec<String> {
    let entry = |text: &&str| {
        json!({ "Id": "", "Created": 7, "CreatedBy": text, "Tags": null,
            "Size": 0, "Comment": "" })
    };
    let history = newest_first.iter().map(entry).collect();
    let origin = origin(&[(HISTORY, Some(history))]).await;
    let lines = origin.pointer("/rebuilt/lines").and_then(Value::as_array);
    let lines = lines.expect("the history has lines");
    let text = |line: &Value| line["text"].as_str().map(str::to_owned);
    lines.iter().skip(2).filter_map(text).collect()
}

#[tokio::test]
async fn a_rebuilt_dockerfile_marks_what_is_lost() {
    let origin = origin(&[]).await;
    let lines = origin["rebuilt"]["lines"].as_array().expect("lines");
    let line = |line: &Value| {
        (
            line["lost"] == true,
            line["text"].as_str().map(str::to_owned),
        )
    };
    let lines: Vec<_> = lines.iter().map(line).collect();
    let wanted = [
        (true, "# Earlier build stages are not kept in an image."),
        (false, "FROM node:22-alpine"),
        (false, "ARG NPM_TOKEN=•••"),
        (false, "ARG MODE=•••"),
        (false, "LABEL example.token=•••"),
        (false, "ENV DATABASE_URL=••• GREETING=•••"),
        (false, "WORKDIR /app"),
        (true, "COPY package.json ./"),
        (false, "RUN NPM_TOKEN=••• MODE=••• npm ci --omit=dev"),
        (false, "EXPOSE 80/tcp"),
        (false, "HEALTHCHECK •••"),
        (false, "CMD [•••]"),
    ];
    let wanted = wanted.map(|(lost, text)| (lost, Some(text.to_owned())));
    assert_eq!(lines, wanted);
    let layers = origin["layers"].as_array().expect("layers");
    assert_eq!(layers.len(), 11, "the base is one layer: {layers:?}");
    let base = json!({ "text": "FROM node:22-alpine", "size": 9_000_388 });
    assert_eq!(layers.last(), Some(&base));
    assert_eq!(layers[3]["size"], 201_000_000);
}

#[tokio::test]
async fn an_image_with_no_history_has_no_rebuilt_dockerfile() {
    let gone = origin(&[(HISTORY, None)]).await;
    assert_eq!(
        (&gone["rebuilt"], &gone["layers"]),
        (&Value::Null, &json!([]))
    );
    assert!(gone["run"].is_string(), "the rest is there: {gone}");

    let alone = origin(&[("images_json.json", Some(json!([])))]).await;
    let lines = &alone["rebuilt"]["lines"];
    let no_base = "# The base image was not found on this host.";
    assert_eq!(lines[1], json!({ "text": no_base, "lost": true }));
    assert_eq!(lines[2]["text"], "ADD rootfs.tar.gz /");
}

/// The forms of Docker 28.1.1, whose classic builder and `BuildKit` both ran here.
#[tokio::test]
async fn a_run_line_hides_its_build_arguments() {
    let nop = "/bin/sh -c #(nop) ";
    let rows = [
        // The classic builder, which sorts the names and never tells a value before.
        (
            vec![
                "|2 MODE= TOKEN=forbidden two words /bin/sh -c echo a | cat".to_owned(),
                format!("{nop} ARG MODE=slow"),
                format!("{nop} ARG TOKEN"),
            ],
            "RUN MODE=••• TOKEN=••• echo a | cat",
        ),
        // BuildKit.
        (
            vec![
                "RUN |2 TOKEN=forbidden two words MODE= /bin/sh -c echo a | cat # buildkit".into(),
                "ARG MODE=".into(),
                "ARG TOKEN=forbidden two words".into(),
            ],
            "RUN TOKEN=••• MODE=••• echo a | cat",
        ),
        // A value with a part that looks like a name.
        (
            vec![
                "|1 TOKEN=x forbidden== /bin/sh -c make".into(),
                format!("{nop} ARG TOKEN"),
            ],
            "RUN TOKEN=••• make",
        ),
        // The declaration is not in the history, so no name is sure.
        (
            vec!["|1 forbidden=x /bin/sh -c make".into()],
            "RUN ••• make",
        ),
        // A value with a shell of its own.
        (
            vec![
                "|1 TOKEN=a /bin/sh -c forbidden /bin/sh -c make".into(),
                format!("{nop} ARG TOKEN"),
            ],
            "RUN ••• make",
        ),
        // The same with a command that has no shell: nothing is sure.
        (
            vec![
                "RUN |1 TOKEN=a /bin/sh -c forbidden /bin/echo b # buildkit".into(),
                "ARG TOKEN=a /bin/sh -c forbidden".into(),
            ],
            "RUN •••",
        ),
        (
            vec![
                "|1 TOKEN=forbidden /bin/echo b".into(),
                format!("{nop} ARG TOKEN"),
            ],
            "RUN •••",
        ),
        (vec!["|x forbidden".into()], "RUN •••"),
        // Another shell.
        (
            vec![
                "RUN |1 TOKEN=forbidden /bin/bash -o pipefail -c make # buildkit".into(),
                "ARG TOKEN=forbidden".into(),
                "SHELL [/bin/bash -o pipefail -c]".into(),
            ],
            "RUN TOKEN=••• make",
        ),
        // No build argument: the command stays.
        (
            vec!["RUN /bin/sh -c A=1 make # buildkit".into()],
            "RUN A=1 make",
        ),
        (vec!["/bin/sh -c A=1 make".into()], "RUN A=1 make"),
    ];
    for (history, wanted) in rows {
        let history: Vec<&str> = history.iter().map(String::as_str).collect();
        let lines = lines_of(&history).await;
        assert_eq!(
            lines.last().map(String::as_str),
            Some(wanted),
            "{history:?}"
        );
    }
}

#[tokio::test]
async fn a_line_of_either_builder_shows_no_value() {
    let nop = "/bin/sh -c #(nop) ";
    let rows = [
        (
            format!("{nop} CMD [\"sh\" \"-c\" \"forbidden\"]"),
            "CMD [\"sh\", •••]",
        ),
        (format!("{nop} CMD [\"sh\"]"), "CMD [\"sh\"]"),
        (
            format!("{nop} CMD [\"run --password forbidden\"]"),
            "CMD [\"run\", •••]",
        ),
        ("CMD [run --password forbidden]".into(), "CMD •••"),
        ("CMD []".into(), "CMD []"),
        (format!("{nop}COPY file:0f in /srv "), "COPY file:0f /srv"),
        (
            "ADD https://me:forbidden@x/y /z # buildkit".into(),
            "ADD ••• /z",
        ),
        (
            "ENV GREETING=a forbidden=b EMPTY=".into(),
            "ENV GREETING=••• EMPTY=•••",
        ),
        ("ENV forbidden".into(), "ENV •••"),
        ("ARG A B=forbidden C=d".into(), "ARG A B=•••"),
        ("ONBUILD ENV A=forbidden".into(), "ONBUILD •••"),
        (format!("{nop} VOLUME [/data /x]"), "VOLUME /data /x"),
        (String::new(), "# A layer with no command."),
    ];
    for (entry, wanted) in rows {
        assert_eq!(lines_of(&[&entry]).await, [wanted], "{entry}");
    }
}

#[tokio::test]
async fn a_rebuilt_run_command_masks_values() {
    let run = origin(&[]).await["run"].take();
    let wanted = concat!(
        "docker run -d --name shop-api-1 --restart unless-stopped ",
        "-p 8080:80 -p 127.0.0.1::9229 -v •••:/app/src:ro -v shop_cache:/cache ",
        "--network shop_admin --network shop_default --cpus 1.5 --memory 1g ",
        "-e DATABASE_URL=••• -e EMPTY=••• -e GREETING=••• shop-api:dev •••",
    );
    assert_eq!(run, wanted);

    // What the image sets is no part of the command.
    let mut plain = fixture(&container());
    plain["Config"]["Env"] = json!(["PATH=/usr/bin"]);
    plain["Config"]["Cmd"] = json!(["node"]);
    plain["HostConfig"] = json!({ "NetworkMode": format!("container:{}", "b".repeat(64)) });
    plain["Mounts"] = json!([{ "Type": "volume", "Name": "0f".repeat(32), "Destination": "/v v" }]);
    let run = origin(&[(&container(), Some(plain.clone()))]).await["run"].take();
    let joined = "b".repeat(64);
    let wanted = format!(
        "docker run -d --name shop-api-1 -v '/v v' --network container:{joined} shop-api:dev"
    );
    assert_eq!(run, wanted);

    // With no entrypoint the first word is the program.
    plain["Config"]["Entrypoint"] = Value::Null;
    plain["Config"]["Cmd"] = json!(["sh", "-c", "forbidden"]);
    let run = origin(&[(&container(), Some(plain))]).await["run"].take();
    let end = format!("--entrypoint '' shop-api:dev sh {MARK}");
    assert!(run.as_str().is_some_and(|run| run.ends_with(&end)), "{run}");
}

#[tokio::test]
async fn a_container_lists_its_network_neighbors() {
    let networks = origin(&[]).await["networks"].take();
    let neighbor = |letter: &str, name: &str, address: &str, aliases: &[&str]| {
        let id = letter.repeat(64);
        json!({ "id": id, "name": name, "address": address, "aliases": aliases })
    };
    // A stopped container has no address, and one more network has the same name.
    let wanted = json!([
        {
            "name": "shop_admin",
            "driver": "macvlan",
            "address": "172.20.0.2",
            "gateway": "172.20.0.1",
            "aliases": [],
            "neighbors": [neighbor("b", "shop-db-1", "172.20.0.3", &[])],
        },
        {
            "name": "shop_default",
            "driver": "bridge",
            "address": "172.19.0.4",
            "gateway": "172.19.0.1",
            "aliases": ["api", "shop-api-1"],
            "neighbors": [
                neighbor("b", "shop-db-1", "172.19.0.2", &["db"]),
                neighbor("c", "shop-web-1", "172.19.0.3", &[]),
            ],
        },
    ]);
    assert_eq!(networks, wanted);
}

#[tokio::test]
async fn the_changes_of_a_container_are_listed_by_kind_up_to_500() {
    let file = format!("containers_{}_changes.json", "a".repeat(64));
    let few = origin(&[]).await;
    let change = |kind: &str, path: &str| json!({ "kind": kind, "path": path });
    let wanted = json!([
        change("changed", "/srv/settings.json"),
        change("added", "/srv/out/report.pdf"),
        change("deleted", "/srv-old"),
    ]);
    assert_eq!(
        (&few["changes"], &few["truncated"]),
        (&wanted, &json!(false))
    );

    let added = (0..501).map(|n| json!({ "Path": format!("/{n}"), "Kind": 1 }));
    let many = origin(&[(&file, Some(added.collect()))]).await;
    assert_eq!(many["changes"].as_array().map(Vec::len), Some(500));
    assert_eq!(many["truncated"], true);

    let none = origin(&[(&file, None)]).await;
    assert_eq!(none["changes"], Value::Null, "the engine did not say it");
    assert_eq!(none["layers"].as_array().map(Vec::len), Some(11));
}

#[tokio::test]
async fn a_reveal_gives_the_values_that_the_detail_marks() {
    let (fake, _files) = engine(&[]);
    let engine = fake.connect(&Limits::default()).await.expect("it connects");
    let values = engine.reveal(&"a".repeat(64)).await;
    let values = values.expect("the fake has the container");
    assert!(!format!("{values:?}").contains("forbidden"), "{values:?}");
    let label = |key: &str, value: &str| json!({ "key": key, "value": value });
    let wanted = json!({
        "environment": [
            { "name": "DATABASE_URL", "value": "postgres://sa:forbidden=env@db/shop" },
            { "name": "EMPTY", "value": "" },
            { "name": "PATH", "value": "/usr/bin" },
            { "name": "GREETING", "value": "forbidden words" },
        ],
        "arguments": ["node", "dist/server.js", "--token=forbidden-argument"],
        "check": ["curl forbidden-check"],
        "check_output": "forbidden-health-output",
        "labels": [
            label("com.docker.compose.project", "shop"),
            label("com.docker.compose.project.config_files", "/forbidden/shop/compose.yaml"),
            label("com.docker.compose.project.working_dir", "/forbidden/shop"),
            label("com.docker.compose.service", "api"),
            label("example.token", "forbidden-label-value"),
        ],
        "mounts": [
            { "destination": "/app/src", "source": "/forbidden/bind source" },
            { "destination": "/cache", "source": "/forbidden/volume" },
        ],
        "truncated": false,
    });
    assert_eq!(json!(values), wanted);
}
