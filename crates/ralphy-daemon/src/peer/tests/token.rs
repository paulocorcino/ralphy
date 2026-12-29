//! The access token of a peer with a tunnel, which is a sealed secret beside its descriptor.

use super::*;
use crate::sealed::{ensure_store_key, Secret};

const HOST: &str = "01ARZ3NDEKTSV4RRFFQ69G5FC0";
const OTHER: &str = "01ARZ3NDEKTSV4RRFFQ69G5FC1";

/// A host reached through a tunnel, whose access token is `deadbeef`.
fn host(id: &str) -> PeerDescriptor {
    let tunnel = "[tunnel]\ndestination = \"svrapp\"\npeer_port = 7257\nlocal_port = 7401\n";
    let text = descriptor_toml(id, 7401) + tunnel;
    toml::from_str(&text).expect("a descriptor with a tunnel")
}

/// A sealed store that knows both hosts.
fn store() -> tempfile::TempDir {
    let store = tempfile::tempdir().unwrap();
    ensure_store_key(store.path()).unwrap();
    for id in [HOST, OTHER] {
        write_descriptor(store.path(), &host(id)).unwrap();
    }
    store
}

fn token_file(store: &Path) -> std::path::PathBuf {
    let id = HOST.to_owned();
    Secret::PeerToken { id }.path_in(store)
}

/// Both go into `{:?}` of a refusal or of a failed handshake.
#[test]
fn the_debug_text_of_a_peer_has_no_token() {
    let host = host(HOST);
    let description = DaemonDescription {
        daemon_id: Some(HOST.to_owned()),
        name: None,
        avatar: None,
        environment: "Linux".to_owned(),
        os: "linux".to_owned(),
        port: 7257,
        protocol_version: PEER_PROTOCOL_VERSION,
        require_token: true,
        autostart: false,
        running: true,
        open_consoles: Some(0),
        socket: None,
        token: Some(host.token.clone()),
    };
    for text in [format!("{host:?}"), format!("{description:?}")] {
        assert!(text.contains(HOST), "{text}");
        assert!(!text.contains("deadbeef"), "{text}");
    }
}

#[test]
fn a_tunnel_descriptor_holds_no_token() {
    let store = store();
    let path = store.path().join("peers").join(format!("{HOST}.toml"));
    let text = std::fs::read_to_string(path).unwrap();
    assert!(!text.contains("token"), "{text}");
    let sealed = std::fs::read(token_file(store.path())).unwrap();
    assert!(!sealed.windows(8).any(|part| part == b"deadbeef"));
    let (accepted, rejected) = read_store(&store.path().join("peers"));
    assert!(rejected.is_empty(), "{rejected:?}");
    assert_eq!(accepted, [host(HOST), host(OTHER)]);
}

#[test]
fn a_closed_peer_token_keeps_the_other_peers() {
    let store = store();
    let peers = store.path().join("peers");
    let read_closed = || {
        let (accepted, rejected) = read_store(&peers);
        assert_eq!(accepted, [host(OTHER)]);
        let [PeerReject::ClosedToken { host: closed, .. }] = rejected.as_slice() else {
            panic!("one closed token: {rejected:?}");
        };
        let without_token = PeerDescriptor {
            token: String::new(),
            ..host(HOST)
        };
        assert_eq!(**closed, without_token);
        assert_eq!(known_in(&peers), [host(OTHER), without_token]);
        rejected[0].why()
    };
    std::fs::write(token_file(store.path()), b"RALPHY-SEALED 1\n").unwrap();
    let why = read_closed();
    assert!(why.contains("token of a peer does not open"), "{why}");
    assert!(why.contains(&format!("peers/{HOST}.token")), "{why}");
    assert!(why.contains("ralphy host add"), "{why}");
    std::fs::remove_file(token_file(store.path())).unwrap();
    let why = read_closed();
    assert!(why.contains("not in the Ralphy store"), "{why}");
}

#[test]
fn a_closed_token_leaves_the_list_with_its_peer() {
    let store = store();
    let peers = store.path().join("peers");
    std::fs::write(token_file(store.path()), b"RALPHY-SEALED 1\n").unwrap();
    let listed = || crate::sealed::KEPT.closed_in(store.path()).len();
    read_store(&peers);
    assert_eq!(listed(), 1);
    // Another process removes the host.
    std::fs::remove_file(peers.join(format!("{HOST}.toml"))).unwrap();
    std::fs::remove_file(token_file(store.path())).unwrap();
    read_store(&peers);
    assert_eq!(listed(), 0);
}

/// The reason is shown in the ADE and written to the log.
#[test]
fn a_descriptor_that_does_not_read_quotes_no_token() {
    let text = descriptor_toml(HOST, 7257).replace("\"deadbeef\"", "\"deadbeef");
    let (_, rejected) = fold(&[("a.toml".to_owned(), text)]);
    let why = rejected[0].why();
    assert!(why.contains("a.toml") && !why.contains("dead"), "{why}");
}
