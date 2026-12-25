//! The move of the token of a peer out of its descriptor.

use super::*;
use crate::sealed::first_sealing;

const DESCRIPTOR: &str = "daemon_id = \"p1\"\ntoken = \"peer-tok\"\nfuture = \"kept\"\n";
const TUNNEL: &str = "[tunnel]\ndestination = \"svrapp\"\n";

#[test]
fn the_token_of_a_tunnel_descriptor_moves_and_a_wsl_one_stays() {
    let store = tempfile::tempdir().unwrap();
    let peers = store.path().join("peers");
    std::fs::create_dir(&peers).unwrap();
    std::fs::write(peers.join("p1.toml"), format!("{DESCRIPTOR}{TUNNEL}")).unwrap();
    std::fs::write(peers.join("wsl.toml"), DESCRIPTOR).unwrap();

    let result = first_sealing(store.path(), &[]);
    assert!(result.closed.is_empty(), "{:?}", result.closed);
    assert!(result.undone.is_empty(), "{:?}", result.undone);

    let secret = Secret::PeerToken {
        id: "p1".to_owned(),
    };
    let file = std::fs::read(secret.path_in(store.path())).unwrap();
    assert!(blob::is_sealed(&file));
    let value = open_sealed(store.path(), &secret).unwrap().unwrap();
    assert_eq!(value.as_slice(), b"peer-tok");
    let text = std::fs::read_to_string(peers.join("p1.toml")).unwrap();
    assert!(!text.contains("token"), "{text}");
    assert!(text.contains("future = \"kept\"") && text.contains("svrapp"));
    let wsl = std::fs::read_to_string(peers.join("wsl.toml")).unwrap();
    assert_eq!(wsl, DESCRIPTOR);
    assert!(!peers.join("wsl.token").exists());
    let record = std::fs::read_to_string(store.path().join("sealing.json")).unwrap();
    assert!(record.contains("peer-token"), "{record}");
}
