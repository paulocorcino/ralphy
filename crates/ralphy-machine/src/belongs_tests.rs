//! What a process belongs to, from recorded system data in `tests/fixtures/belongs/`.

use serde_json::Value;

use crate::cgroup::{holder, Container, Engine, Holder};
use crate::services::{CoalitionMember, Services};

fn container(engine: Engine, id: &str) -> Holder {
    Holder::Container(Container {
        engine,
        id: id.to_owned(),
    })
}

#[test]
fn a_cgroup_text_names_its_container_or_unit() {
    let cases = [
        (
            include_str!("../tests/fixtures/belongs/cgroup-v1-docker.txt"),
            Some(container(Engine::Docker, "3f8a1c0b9e2d")),
        ),
        (
            include_str!("../tests/fixtures/belongs/cgroup-v2-docker.txt"),
            Some(container(Engine::Docker, "3f8a1c0b9e2d")),
        ),
        (
            include_str!("../tests/fixtures/belongs/cgroup-v2-containerd.txt"),
            Some(container(Engine::Containerd, "a0b1c2d3e4f5")),
        ),
        (
            include_str!("../tests/fixtures/belongs/cgroup-v2-podman.txt"),
            Some(container(Engine::Podman, "9e8d7c6b5a4f")),
        ),
        (
            include_str!("../tests/fixtures/belongs/cgroup-v1-unit.txt"),
            Some(Holder::Unit("cron.service".to_owned())),
        ),
        (
            include_str!("../tests/fixtures/belongs/cgroup-v2-root.txt"),
            None,
        ),
    ];
    for (text, expected) in cases {
        assert_eq!(holder(text), expected, "{text}");
    }
}

fn records(json: &str) -> Vec<Value> {
    let value: Value = serde_json::from_str(json).expect("the fixture is JSON");
    value.as_array().expect("a list of records").clone()
}

fn pid(record: &Value) -> u32 {
    u32::try_from(record["pid"].as_u64().expect("a pid")).expect("a small pid")
}

#[test]
fn the_windows_services_are_listed_by_pid() {
    let list = records(include_str!(
        "../tests/fixtures/belongs/windows-services.json"
    ));
    let services = Services::windows(list.iter().map(|record| {
        let name = record["service"].as_str().expect("a service name");
        (pid(record), name.to_owned())
    }));
    assert_eq!(
        services.of(1184),
        ["CryptSvc", "Dnscache", "LanmanWorkstation"]
    );
    assert_eq!(services.of(1408), ["nsi"]);
    assert_eq!(services.of(4242), [""; 0], "a PID with no service");
    assert_eq!(services.of(0), [""; 0], "a service not running yet");
}

#[test]
fn a_macos_coalition_names_its_leader() {
    let list = records(include_str!(
        "../tests/fixtures/belongs/macos-coalitions.json"
    ));
    let members: Vec<CoalitionMember> = list
        .iter()
        .map(|record| CoalitionMember {
            pid: pid(record),
            parent: record["parent"]
                .as_u64()
                .map(|parent| u32::try_from(parent).expect("a small pid")),
            coalition: record["coalition"].as_u64().expect("a coalition id"),
        })
        .collect();
    let path_of = |wanted: u32| {
        list.iter()
            .find(|record| pid(record) == wanted)
            .and_then(|record| record["path"].as_str().map(str::to_owned))
    };
    let services = Services::coalitions(&members, path_of);
    let mds = "/System/Library/Frameworks/CoreServices.framework/Frameworks/\
               Metadata.framework/Versions/A/Support/mds";
    let mail = "/System/Applications/Mail.app/Contents/MacOS/Mail";
    assert_eq!(services.of(340), [mds]);
    assert_eq!(services.of(120), [mds]);
    assert_eq!(
        services.of(650),
        [mail],
        "a helper is named by the app that started it"
    );
    assert_eq!(services.of(610), [""; 0], "alone in its coalition");
    assert_eq!(services.of(1), [""; 0], "alone in its coalition");
}
