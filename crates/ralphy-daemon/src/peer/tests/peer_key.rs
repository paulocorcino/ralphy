//! The mark that a tunnel uses the peer key, in place of the path of its file.

use super::*;
use crate::peer::key::key_path_in;

const HOST: &str = "01ARZ3NDEKTSV4RRFFQ69G5FC0";

/// The tunnel that `store` reads from a descriptor that names the key file `path`.
fn read_with(store: &Path, path: &Path) -> TunnelSpec {
    let peers = store.join("peers");
    std::fs::create_dir_all(&peers).unwrap();
    let text = format!(
        "{}[tunnel]\ndestination = \"svrapp\"\npeer_port = 7257\nlocal_port = 7401\n\
         identity_file = '{}'\n",
        descriptor_toml(HOST, 7401),
        path.display()
    );
    let d: PeerDescriptor = toml::from_str(&text).unwrap();
    write_descriptor(store, &d).unwrap();
    let (accepted, rejected) = read_store(&peers);
    assert!(rejected.is_empty(), "{rejected:?}");
    accepted[0].tunnel.clone().unwrap()
}

#[test]
fn an_old_descriptor_uses_the_peer_key() {
    let root = tempfile::tempdir().unwrap();
    let store = root.path();
    let old = key_path_in(store);
    std::fs::create_dir(store.join("ssh")).unwrap();
    // An older version could name the same folder in another form.
    let same = store
        .join("ssh")
        .join("..")
        .join("ssh")
        .join("peer_ed25519");
    for path in [&old, &same] {
        let spec = read_with(store, path);
        assert!(spec.uses_peer_key, "{}", path.display());
        assert_eq!(spec.identity_file, None);
        let text = toml::to_string(&spec).unwrap();
        assert!(text.contains("uses_peer_key = true"), "{text}");
        assert!(!text.contains("identity_file"), "{text}");
    }

    let marked = read_with(store, &old);
    assert!(marked.with_key_path(store).is_err(), "there is no key yet");
    std::fs::write(&old, "a key").unwrap();
    let running = marked.with_key_path(store).unwrap();
    assert_eq!(running.identity_file, Some(old.display().to_string()));
}

#[test]
fn a_key_file_of_the_operator_keeps_its_path() {
    let root = tempfile::tempdir().unwrap();
    let store = root.path();
    std::fs::create_dir(store.join("ssh")).unwrap();
    for name in [
        "other/peer_ed25519",
        "ssh/id_ed25519",
        "ssh/peer_ed25519.bak",
    ] {
        let path = store.join(name);
        let spec = read_with(store, &path);
        assert!(!spec.uses_peer_key, "{name}");
        assert_eq!(spec.identity_file, Some(path.display().to_string()));
        assert_eq!(spec.with_key_path(store).unwrap(), spec);
    }
}
