use std::fs::File;
use std::time::SystemTime;

use super::*;

const PEER: &str = "01ARZ3NDEKTSV4RRFFQ69G5FC0";
const VAULT: &str = "00112233445566778899aabbccddeeff";

fn age(file: &Path, seconds: u64) {
    let at = SystemTime::now() - Duration::from_secs(seconds);
    let file = File::options().write(true).open(file).unwrap();
    file.set_modified(at).unwrap();
}

/// A store with a leftover of each name in `names`, with the value of a secret in it.
fn store_with(names: &[String], seconds: u64) -> tempfile::TempDir {
    let store = tempfile::tempdir().unwrap();
    std::fs::create_dir(store.path().join("vaults")).unwrap();
    std::fs::create_dir(store.path().join("cloud-storage")).unwrap();
    std::fs::create_dir(store.path().join("peers")).unwrap();
    std::fs::create_dir(store.path().join("ssh")).unwrap();
    for name in names {
        let file = store.path().join(name);
        std::fs::write(&file, "a secret in clear").unwrap();
        age(&file, seconds);
    }
    store
}

fn names(names: &[&str]) -> Vec<String> {
    let whole = |n: &&str| n.replace("ID", VAULT).replace("PEER", PEER);
    names.iter().map(whole).collect()
}

/// Which of `names` are still in `store` after a first sealing, as the daemon runs it.
fn left(store: &Path, names: &[String]) -> Vec<String> {
    let result = crate::sealed::first_sealing(store, &[]);
    assert!(result.undone.is_empty(), "{:?}", result.undone);
    let is_there = |name: &&String| store.join(name).exists();
    names.iter().filter(is_there).cloned().collect()
}

#[test]
fn an_old_leftover_of_each_secret_is_deleted() {
    let leftovers = names(&[
        "daemon-token.tmp-12-0",
        "daemon-totp.tmp-12-1",
        "daemon-totp.pending.tmp-12-2",
        "daemon-device-key.tmp-12-3",
        "daemon-password.tmp-12-4",
        "vaults/peers.grants.json.tmp-12-5",
        "telegram.token.tmp-12-8",
        "events.tokens.tmp-12-9",
        "cloud-storage/google-drive.json.tmp-12-11",
        "telegram.toml.tmp-12-10",
        "vaults/ID.identity.tmp-12-6",
        "vaults/ID.old.identity.tmp-12-7",
        "peers/PEER.token.tmp-12-12",
        "peers/PEER.toml.tmp-12-13",
        "ssh/peer_ed25519.0011223344556677.passphrase.tmp-12-14",
    ]);
    let store = store_with(&leftovers, 90);
    // It is deleted before the store key is opened, so also when the store key does not open.
    std::fs::write(store.path().join("store-key"), "damaged").unwrap();
    let none: [String; 0] = [];
    assert_eq!(left(store.path(), &leftovers), none);
}

#[test]
fn a_young_leftover_stays() {
    let leftovers = names(&["daemon-token.tmp-12-0", "vaults/ID.identity.tmp-12-1"]);
    let store = store_with(&leftovers, 20);
    assert_eq!(left(store.path(), &leftovers), leftovers);
}

#[test]
fn a_near_name_stays() {
    let near = names(&[
        "daemon-token",
        "daemon-token.tmp",
        "daemon-token.tmp-12",
        "daemon-token.tmp-12-",
        "daemon-token.tmp-12-x",
        "daemon-token.tmp-12-3-4",
        "my-daemon-token.tmp-12-0",
        "daemon.toml.tmp-12-0",
        "vaults/daemon-token.tmp-12-0",
        "vaults/ID.json.tmp-12-0",
        "vaults/notes.identity.tmp-12-0",
        "ID.identity.tmp-12-0",
        "peers/notes.token.tmp-12-0",
        "peers/PEER.json.tmp-12-0",
        "PEER.token.tmp-12-0",
        "ssh/peer_ed25519.tmp-12-0",
        "ssh/peer_ed25519.0011223344556677.tmp-12-0",
        "ssh/peer_ed25519.notes.passphrase.tmp-12-0",
    ]);
    let store = store_with(&near, 90);
    assert_eq!(left(store.path(), &near), near);
}

/// No platform-neutral call makes a folder older, so the least age is zero here.
#[test]
fn a_folder_stays() {
    let store = tempfile::tempdir().unwrap();
    let folder = store.path().join("daemon-token.tmp-12-0");
    std::fs::create_dir(&folder).unwrap();
    std::thread::sleep(Duration::from_millis(50));
    let item = std::fs::read_dir(store.path()).unwrap().next().unwrap();
    assert!(!is_old_file(&item.unwrap(), Duration::ZERO));
}
