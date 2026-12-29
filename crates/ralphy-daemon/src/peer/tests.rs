use super::client::{classify_address, classify_unreachable, PeerStatus};
use super::*;
use std::path::Path;

fn descriptor_toml(daemon_id: &str, port: u16) -> String {
    format!(
        r#"
daemon_id = "{daemon_id}"
name = "anvil"
avatar = "🐙"
address = "127.0.0.1"
port = {port}
environment = "WSL: Ubuntu-22.04"
token = "deadbeef"
protocol_version = {PEER_PROTOCOL_VERSION}
"#
    )
}

mod fold;
mod peer_key;
mod token;

#[test]
fn read_store_of_missing_dir_is_empty() {
    let dir = tempfile::tempdir().unwrap();
    let (accepted, rejected) = read_store(&dir.path().join("no-such-peers"));
    assert_eq!(accepted, Vec::<PeerDescriptor>::new());
    assert_eq!(rejected, Vec::<PeerReject>::new());
}

/// ADR-0070 D4: a store that exists but cannot be listed is a failure the
/// fleet view shows, not an empty fleet. A FILE where the directory should be
/// makes `read_dir` fail with a kind other than `NotFound` on every OS.
#[test]
fn an_unreadable_store_is_a_failure_not_an_empty_fleet() {
    let dir = tempfile::tempdir().unwrap();
    let store = dir.path().join("peers");
    std::fs::write(&store, "a file, not a directory").unwrap();
    let kind = std::fs::read_dir(&store).unwrap_err().kind();
    assert_ne!(
        kind,
        std::io::ErrorKind::NotFound,
        "the fixture must not read as missing"
    );
    let (accepted, rejected) = read_store(&store);
    assert_eq!(accepted, Vec::<PeerDescriptor>::new());
    assert_eq!(rejected.len(), 1, "one failure: {rejected:?}");
    assert!(
        rejected[0].why().contains("cannot be read"),
        "{}",
        rejected[0].why()
    );
}

#[test]
fn read_store_sorts_by_file_name_and_skips_non_toml() {
    let dir = tempfile::tempdir().unwrap();
    std::fs::write(dir.path().join("b.toml"), descriptor_toml("01BBB", 2)).unwrap();
    std::fs::write(dir.path().join("a.toml"), descriptor_toml("01AAA", 1)).unwrap();
    std::fs::write(dir.path().join("README.md"), "not a descriptor").unwrap();
    let (accepted, rejected) = read_store(dir.path());
    let ids: Vec<&str> = accepted.iter().map(|d| d.daemon_id.as_str()).collect();
    assert_eq!(ids, vec!["01AAA", "01BBB"], "sorted by file name");
    assert!(
        rejected.is_empty(),
        "a non-toml file is skipped, not rejected"
    );
}

/// A tunnel section written before `local_name` dials the peer's name; one
/// written with an empty name dials no name.
#[test]
fn an_old_tunnel_section_takes_the_peer_name_and_an_empty_one_takes_none() {
    let dir = tempfile::tempdir().unwrap();
    let tunnel = "[tunnel]\ndestination = \"paulo@192.168.1.20\"\npeer_port = 7257\n\
                  local_port = 7401\n";
    let old = format!("{}{tunnel}", descriptor_toml("01AAA", 7401));
    let empty = format!("{old}local_name = \"\"\n").replace("01AAA", "01BBB");
    std::fs::write(dir.path().join("a.toml"), old).unwrap();
    std::fs::write(dir.path().join("b.toml"), empty).unwrap();
    let (accepted, rejected) = read_store(dir.path());
    assert!(rejected.is_empty(), "{rejected:?}");
    let names: Vec<Option<String>> = accepted
        .iter()
        .map(|d| d.tunnel_spec().unwrap().local_name)
        .collect();
    assert_eq!(names, [Some("anvil".to_owned()), Some(String::new())]);
    let empty_spec = accepted[1].tunnel_spec().unwrap();
    assert_eq!(
        tunnel::by_name_options(&empty_spec.destination, empty_spec.local_name.as_deref()),
        None
    );
}

#[test]
fn environment_label_names_the_distro() {
    assert_eq!(
        environment_label(Some("Ubuntu-22.04"), "linux", Some("Ubuntu 22.04")),
        "WSL: Ubuntu-22.04",
        "inside WSL the registered distro name wins over the release"
    );
    assert_eq!(environment_label(None, "windows", None), "Windows");
    assert_eq!(environment_label(None, "linux", None), "Linux");
    assert_eq!(environment_label(None, "macos", None), "macOS");
    assert_eq!(environment_label(None, "freebsd", None), "freebsd");
    assert_eq!(
        environment_label(None, "linux", Some("Ubuntu 24.04")),
        "Ubuntu 24.04"
    );
    assert_eq!(
        environment_label(None, "macos", Some("macOS 15")),
        "macOS 15"
    );
    assert_eq!(
        environment_label(None, "windows", Some("Windows 10.0.26200")),
        "Windows",
        "Windows keeps its plain name"
    );
}

#[test]
fn linux_release_reads_name_and_version() {
    let ubuntu = "PRETTY_NAME=\"Ubuntu 24.04.1 LTS\"
NAME=\"Ubuntu\"
VERSION_ID=\"24.04\"
ID=ubuntu
";
    assert_eq!(linux_release(ubuntu).as_deref(), Some("Ubuntu 24.04"));
    let debian = "PRETTY_NAME=\"Debian GNU/Linux 12 (bookworm)\"
NAME=\"Debian GNU/Linux\"
VERSION_ID=\"12\"
";
    assert_eq!(linux_release(debian).as_deref(), Some("Debian 12"));
    let arch = "NAME=\"Arch Linux\"
PRETTY_NAME=\"Arch Linux\"
ID=arch
BUILD_ID=rolling
";
    assert_eq!(
        linux_release(arch).as_deref(),
        Some("Arch Linux"),
        "a rolling release has no VERSION_ID"
    );
    assert_eq!(
        linux_release(
            "ID=custom
VERSION_ID=1
"
        ),
        None
    );
}

#[test]
fn macos_release_keeps_the_major_version() {
    assert_eq!(
        macos_release(
            "15.3.1
"
        )
        .as_deref(),
        Some("macOS 15")
    );
    assert_eq!(macos_release("26.0").as_deref(), Some("macOS 26"));
    assert_eq!(
        macos_release("10.15.7").as_deref(),
        Some("macOS 10.15"),
        "before macOS 11 the minor names the release"
    );
    assert_eq!(macos_release(""), None);
}

#[test]
fn writer_emits_every_announced_field() {
    let dir = tempfile::tempdir().unwrap();
    let d = PeerDescriptor {
        daemon_id: "01WRITE".into(),
        name: "anvil".into(),
        avatar: "🐙".into(),
        address: "127.0.0.1".into(),
        port: 7443,
        environment: "WSL: Ubuntu-22.04".into(),
        os: String::new(),
        token: "tok-abc".into(),
        protocol_version: PEER_PROTOCOL_VERSION,
        tunnel: None,
        nudge: Some(NudgeSpec {
            distro: "Ubuntu-22.04".into(),
            unit: "ralphy-daemon.service".into(),
        }),
    };
    let path = write_descriptor(dir.path(), &d).unwrap();
    assert!(path.ends_with("01WRITE.toml"));
    assert_eq!(
        path.parent().unwrap(),
        dir.path().join("peers"),
        "the descriptor lands in <store>/peers/"
    );

    let back: PeerDescriptor = toml::from_str(&std::fs::read_to_string(&path).unwrap()).unwrap();
    assert_eq!(back.daemon_id, "01WRITE");
    assert_eq!(back.name, "anvil");
    assert_eq!(back.avatar, "🐙");
    assert_eq!(back.address, "127.0.0.1");
    assert_eq!(back.port, 7443, "the BOUND port is announced");
    assert_eq!(back.environment, "WSL: Ubuntu-22.04");
    assert_eq!(back.token, "tok-abc");
    assert_eq!(back.protocol_version, PEER_PROTOCOL_VERSION);
    assert_eq!(back.nudge.unwrap().unit, "ralphy-daemon.service");
}

#[test]
fn classify_refuses_non_loopback_address() {
    assert!(
        matches!(
            classify_address("10.0.0.5"),
            Some(PeerStatus::Refused { .. })
        ),
        "a routable address must never be dialled"
    );
    assert!(matches!(
        classify_address("not-an-ip"),
        Some(PeerStatus::Refused { .. })
    ));
    assert_eq!(classify_address("127.0.0.1"), None);
    assert_eq!(classify_address("::1"), None);
    // A refusal must NAME the address, so the operator can find the descriptor
    // that carries it — "refused" alone is not a diagnosis.
    let why = classify_address("10.0.0.5")
        .unwrap()
        .diagnosis("WSL: Ubuntu");
    assert!(
        why.contains("10.0.0.5") && why.contains("loopback"),
        "got: {why}"
    );
}

/// The two opposite situations one `unreachable` used to cover. A stopped distro
/// is the ordinary case and must not read as a fault; a running distro whose
/// daemon is silent must say so, because the operator's next act differs.
#[test]
fn a_failed_dial_separates_a_stopped_distro_from_a_dead_daemon() {
    let stopped = classify_unreachable(Some("Ubuntu-22.04"), Some(false), "refused".into());
    assert_eq!(stopped.state(), "asleep");
    let asleep = stopped.diagnosis("WSL: Ubuntu-22.04");
    assert!(asleep.contains("Ubuntu-22.04"), "got: {asleep}");

    let dead = classify_unreachable(Some("Ubuntu-22.04"), Some(true), "refused".into());
    assert_eq!(dead.state(), "unreachable");
    let why = dead.diagnosis("WSL: Ubuntu-22.04");
    assert!(
        why.contains("is running, but its daemon is not"),
        "a running distro must be named as such: {why}"
    );
    assert!(
        why.contains("refused"),
        "the underlying dial error must survive: {why}"
    );
}

/// A host that could not be asked, and a peer with no distro to ask about, must
/// both land on the diagnosis that assumes nothing. Inventing "asleep" from an
/// unanswered question is the same bug this change exists to remove.
#[test]
fn an_unasked_host_invents_no_verdict() {
    for status in [
        classify_unreachable(Some("Ubuntu-22.04"), None, "refused".into()),
        classify_unreachable(None, None, "refused".into()),
        // A non-WSL peer: liveness is unknowable, whatever the host answered.
        classify_unreachable(None, Some(false), "refused".into()),
    ] {
        assert_eq!(status.state(), "unreachable", "got: {status:?}");
        assert_eq!(
            status,
            PeerStatus::Unreachable {
                why: "refused".into()
            },
            "the dial error must be carried through untouched"
        );
    }
}

#[test]
fn a_token_that_is_being_read_does_not_ask_for_work() {
    let reading = PeerStatus::Unauthorized {
        tunnel: true,
        reading: true,
    };
    assert_eq!(
        reading.diagnosis("Linux"),
        "Linux has a new access token. Ralphy is reading it."
    );
    let over = PeerStatus::Unauthorized {
        tunnel: true,
        reading: false,
    };
    assert!(over.diagnosis("Linux").contains("Add the host again."));
}

#[test]
fn diagnosis_always_names_the_environment() {
    let env = "WSL: Ubuntu-22.04";
    for status in [
        PeerStatus::Reachable,
        PeerStatus::Unauthorized {
            tunnel: false,
            reading: false,
        },
        PeerStatus::Unauthorized {
            tunnel: true,
            reading: false,
        },
        PeerStatus::Unauthorized {
            tunnel: true,
            reading: true,
        },
        PeerStatus::VersionMismatch {
            theirs: 999,
            ours: 1,
        },
        PeerStatus::Asleep {
            distro: "Ubuntu-22.04".into(),
        },
        PeerStatus::Unreachable { why: "boom".into() },
        PeerStatus::Refused { why: "boom".into() },
    ] {
        let d = status.diagnosis(env);
        assert!(
            d.contains(env),
            "{status:?} diagnosis lost the environment: {d}"
        );
    }
}

use super::tunnel::Ensured::Started;

#[test]
fn tunnel_diagnoses_name_the_host_and_never_wsl() {
    use super::client::classify_tunnel;
    let closed = classify_tunnel("svrapp", Ok(Started), String::new(), None);
    let failed = "no ssh program found: install OpenSSH".to_owned();
    let failed = classify_tunnel("svrapp", Err(failed), String::new(), None);
    let silent = PeerStatus::TunnelSilent {
        host: "svrapp".into(),
        why: "connection refused".into(),
    };
    for status in [&closed, &failed, &silent] {
        let d = status.diagnosis("Linux");
        assert!(d.contains("The tunnel to svrapp is"), "got: {d}");
        assert!(!d.contains("WSL"), "a tunnel peer is not a distro: {d}");
    }
    assert!(closed.diagnosis("Linux").contains("is opening it again"));
    assert!(failed
        .diagnosis("Linux")
        .contains("could not open it: no ssh program found"));
    let d = silent.diagnosis("Linux");
    assert!(
        d.contains("does not answer: connection refused") && d.ends_with("Start it."),
        "got: {d}"
    );
}

#[test]
fn classify_tunnel_maps_the_ensure_answer() {
    use super::client::classify_tunnel;
    let started = classify_tunnel("svrapp", Ok(Started), "refused".into(), None);
    assert_eq!(started.state(), "tunnel-closed");
    let held = classify_tunnel(
        "svrapp",
        Ok(tunnel::Ensured::Running),
        "refused".into(),
        None,
    );
    assert_eq!(held.state(), "tunnel-silent");
    assert!(held.diagnosis("Linux").contains("refused"));
    let failed = classify_tunnel("svrapp", Err("spawn failed".into()), "refused".into(), None);
    assert_eq!(failed.state(), "tunnel-closed");
    assert!(failed.diagnosis("Linux").contains("spawn failed"));
    let said = classify_tunnel(
        "svrapp",
        Ok(Started),
        "refused".into(),
        Some("Permission denied (publickey).".into()),
    );
    assert_eq!(said.state(), "tunnel-closed");
    let d = said.diagnosis("Linux");
    assert!(
        d.contains("ssh said \"Permission denied (publickey).\"")
            && d.ends_with("opening it again."),
        "got: {d}"
    );
}

#[test]
fn paired_descriptor_refuses_an_id_that_is_not_a_ulid() {
    let mut d = DaemonDescription {
        daemon_id: Some("01ARZ3NDEKTSV4RRFFQ69G5FC0".to_owned()),
        name: Some("svrapp".to_owned()),
        avatar: None,
        environment: "Linux".to_owned(),
        os: "linux".to_owned(),
        port: 7257,
        protocol_version: PEER_PROTOCOL_VERSION,
        require_token: true,
        autostart: true,
        running: true,
        open_consoles: Some(0),
        socket: None,
        token: Some("tok".to_owned()),
    };
    let paired = paired_descriptor(&d, "svrapp", 7401, None).unwrap();
    assert_eq!(
        paired.os, "linux",
        "the host's OS family is kept for the icon"
    );
    d.daemon_id = Some("../../evil".to_owned());
    let err = paired_descriptor(&d, "svrapp", 7401, None).unwrap_err();
    assert!(err.to_string().contains("not a valid id"), "{err}");
}
