//! The ports of a WSL container: the engine knows those of its virtual machine, and a
//! label of `wslc` those of Windows.

use ralphy_containers::{EngineKind, Limits};
use serde_json::{json, Value};

use crate::Fake;

const LONGEST: usize = 64 * 1024;

/// The fields of one port as `wslc` 3.0.5 writes them.
fn mapping() -> Value {
    json!({ "BindingAddress": "127.0.0.1", "ContainerPort": 80, "Family": 2,
        "HostPort": 50675, "Protocol": 6, "VmPort": 20002 })
}

/// [`mapping`] with another value of `field`.
fn with(field: &str, value: impl Into<Value>) -> Value {
    let mut mapping = mapping();
    let fields = mapping.as_object_mut().expect("a mapping is an object");
    fields.insert(field.to_owned(), value.into());
    mapping
}

fn label(version: &str, ports: &[Value], image: &str) -> String {
    json!({ version: { "Flags": 0, "Image": image, "Ports": ports } }).to_string()
}

/// A folder with one container, that the engine publishes on port 20002 of the virtual
/// machine, and with this `label`.
fn container_with(label: Option<&str>, address: &str) -> tempfile::TempDir {
    let id = "a".repeat(64);
    let labels = match label {
        Some(label) => json!({ "com.microsoft.wsl.container.metadata": label }),
        None => json!({}),
    };
    let bound = json!({ "80/tcp": [{ "HostIp": address, "HostPort": "20002" }] });
    let listed = json!([{ "Id": id, "State": "running", "Labels": labels,
        "Ports": [{ "IP": address, "PrivatePort": 80, "PublicPort": 20002, "Type": "tcp" }] }]);
    let inspected = json!({ "Id": id, "Config": { "Image": "x", "Labels": labels },
        "HostConfig": { "PortBindings": bound }, "NetworkSettings": { "Ports": bound } });
    let version = include_str!("../fixtures/docker/version.json");
    let fixtures = tempfile::tempdir().expect("this test needs a temp dir");
    for (name, text) in [
        ("containers_json.json".to_owned(), listed.to_string()),
        (format!("containers_{id}_json.json"), inspected.to_string()),
        ("networks.json".to_owned(), "[]".to_owned()),
        ("version.json".to_owned(), version.to_owned()),
    ] {
        std::fs::write(fixtures.path().join(name), text).expect("a fixture is written");
    }
    fixtures
}

/// The address and the port of the host in the list, in the detail and in the run command.
async fn read(kind: EngineKind, label: Option<&str>, address: &str) -> [Value; 3] {
    let fixtures = container_with(label, address);
    let fake = Fake::serving(fixtures.path(), "1.44");
    let engine = fake.connect(&Limits::default()).await.expect("it connects");
    let id = "a".repeat(64);
    let list = engine.containers(kind).await.expect("the list reads");
    let detail = engine.detail(kind, &id).await.expect("the detail reads");
    let (origin, _) = engine.origin(kind, &id).await.expect("the origin reads");
    let answers = json!([list, detail, origin]).to_string();
    assert!(
        !answers.contains("VmPort"),
        "the label stays hidden: {answers}"
    );
    let ports = |ports: Value| {
        let port = ports
            .pointer("/ports/0")
            .expect("the port of the container");
        assert_eq!(port["private"], 80);
        json!([port["ip"], port["public"]])
    };
    let words: Vec<&str> = origin.run.split_whitespace().collect();
    let at = words.iter().position(|word| *word == "-p");
    let published = at.and_then(|at| words.get(at + 1));
    [
        ports(json!(list.containers.first())),
        ports(json!(detail)),
        json!(published),
    ]
}

#[tokio::test]
async fn a_wsl_container_shows_the_ports_of_windows() {
    let none = || [json!([null, null]), json!([null, null]), json!(null)];
    let shown = |ip: &str, port: u16, run: &str| [json!([ip, port]), json!([ip, port]), json!(run)];
    let real = || shown("127.0.0.1", 50675, "127.0.0.1:50675:80");
    let one = |mapping: Value| Some(label("V1", &[mapping], "x"));
    let room = LONGEST - label("V1", &[mapping()], "").len();
    let rows = [
        (one(mapping()), real()),
        (Some(label("V1", &[json!(7), mapping()], "x")), real()),
        (Some(label("V1", &[mapping()], &"x".repeat(room))), real()),
        (
            Some(label("V1", &[mapping()], &"x".repeat(room + 1))),
            none(),
        ),
        (None, none()),
        (Some("{".to_owned()), none()),
        (Some(label("V2", &[mapping()], "x")), none()),
        // A label that does not say what the engine says.
        (one(with("VmPort", 20003)), none()),
        (one(with("ContainerPort", 81)), none()),
        (one(with("Protocol", 17)), none()),
        (one(with("Family", 23)), none()),
        (one(with("HostPort", 70_000)), none()),
        (one(with("BindingAddress", "example.org")), none()),
        // Windows chose the port, and the label does not name it.
        (
            one(with("HostPort", 0)),
            [
                json!(["127.0.0.1", null]),
                json!(["127.0.0.1", null]),
                json!("127.0.0.1::80"),
            ],
        ),
    ];
    for (label, wanted) in rows {
        let found = read(EngineKind::WslContainers, label.as_deref(), "0.0.0.0").await;
        let start: Option<String> = label.map(|label| label.chars().take(200).collect());
        assert_eq!(found, wanted, "{start:?}");
    }

    let mut six = with("BindingAddress", "::1");
    six["Family"] = json!(23);
    let found = read(EngineKind::WslContainers, one(six).as_deref(), "::").await;
    assert_eq!(found, shown("::1", 50675, "'[::1]:50675:80'"));

    // The label is no fact of another engine.
    let docker = read(
        EngineKind::DockerLinux,
        one(mapping()).as_deref(),
        "0.0.0.0",
    )
    .await;
    assert_eq!(docker, shown("0.0.0.0", 20002, "0.0.0.0:20002:80"));
}
