use std::path::PathBuf;

use super::super::tests::{encrypted, no_keygen, private, private_of};
use super::super::{current_key, ensure_peer_key, key_path_in, lock_for_work};
use super::*;
use crate::owner_only;
use crate::sealed::StoreLock;

/// The base64 of `OTHER`, the public half of [`other`].
const OTHER: &str = "T1RIRVI=";

/// A new key with another public half than the one of [`encrypted`].
fn other(key: &NewKey<'_>) -> Result<()> {
    std::fs::write(key.path, private_of(b"OTHER", "aes256-ctr"))?;
    let public = generation::public_path(key.path);
    Ok(std::fs::write(public, format!("ssh-ed25519 {OTHER} x\n"))?)
}

/// A store with a peer key and no host, whose replacement has made the new key.
fn with_a_new_key() -> tempfile::TempDir {
    let root = tempfile::tempdir().unwrap();
    ensure_peer_key(root.path(), encrypted).unwrap();
    begin(root.path()).unwrap().expect("a replacement");
    make_new_key(root.path(), other).unwrap().expect("a key");
    root
}

/// What a start of the daemon deletes.
fn sweep(store: &Path) {
    let Some(key) = lock_for_work(store).unwrap() else {
        return;
    };
    let failed = key.sweep(&StoreLock::take(store).unwrap());
    assert!(failed.is_empty(), "{failed:?}");
}

fn in_use(store: &Path) -> PeerKey {
    current_key(store).unwrap().expect("a key in use")
}

#[test]
fn a_start_keeps_the_key_that_a_replacement_makes() {
    let root = with_a_new_key();
    let store = root.path();
    let record = Replacement::read(store).unwrap().unwrap();
    assert!(owner_only::is_owner_only(&record_path(store)).unwrap());
    sweep(store);
    let new = new_key(store, &record).unwrap().expect("the new key stays");
    assert_eq!(key_body(&new.public_line), Some(OTHER));
    assert_ne!(in_use(store).path, new.path);
}

/// A stop between the pointer and the end of the old files. The key of an older
/// version is one of them.
#[test]
fn the_files_of_an_old_key_go_after_a_stop() {
    let root = with_a_new_key();
    let store = root.path();
    let old = in_use(store).path;
    std::fs::write(key_path_in(store), private("none")).unwrap();
    let record = Replacement::read(store).unwrap().unwrap();
    let new = new_key(store, &record).unwrap().unwrap();
    generation::point_at(store, &record.generation()).unwrap();
    // Another run read the record before the pointer moved.
    assert_eq!(make_new_key(store, no_keygen).unwrap().unwrap(), new);

    let done = use_new_key(store).unwrap();
    assert!(done.in_use && done.undeleted.is_empty(), "{done:?}");
    assert!(!old.exists() && !key_path_in(store).exists());
    assert_eq!(in_use(store), new);
    assert_eq!(Replacement::read(store).unwrap(), None);
}

#[test]
fn a_descriptor_that_does_not_read_keeps_the_key_in_use() {
    let root = with_a_new_key();
    let store = root.path();
    let before = in_use(store);
    std::fs::create_dir_all(store.join("peers")).unwrap();
    std::fs::write(store.join("peers").join("forge.toml"), "not TOML [").unwrap();
    let why = use_new_key(store).unwrap_err().to_string();
    assert!(why.contains("forge.toml"), "{why}");
    assert_eq!(in_use(store), before);
}

#[test]
fn a_record_that_does_not_read_is_never_no_replacement() {
    let root = with_a_new_key();
    let store = root.path();
    let files = |store: &Path| -> Vec<PathBuf> {
        let list = std::fs::read_dir(store.join("ssh")).unwrap();
        list.map(|item| item.unwrap().path()).collect()
    };
    let before = files(store);
    for text in [
        "not JSON",
        r#"{"version":2,"new":"0011223344556677","hosts":{},"old_bodies":[]}"#,
        r#"{"version":1,"new":"../../notes","hosts":{},"old_bodies":[]}"#,
    ] {
        std::fs::write(record_path(store), text).unwrap();
        for why in [
            begin(store).err(),
            use_new_key(store).err(),
            lock_for_work(store).err(),
        ] {
            let why = format!("{:#}", why.expect("a refusal"));
            assert!(why.contains("peer-key-replacement.json"), "{why}");
        }
        assert_eq!(std::fs::read_to_string(record_path(store)).unwrap(), text);
    }
    assert_eq!(files(store), before);
}

/// A run between the two halves of a removal would find the host again, and name it for
/// good.
#[test]
fn a_removed_host_does_not_come_back_from_a_run() {
    let root = with_a_new_key();
    let store = root.path();
    let host = host();
    write_descriptor(store, &host).unwrap();
    let is_known = || !crate::peer::known_in(&store.join("peers")).is_empty();
    std::thread::scope(|scope| {
        let run = KeyLock::take(store).unwrap();
        let removal = scope.spawn(|| remove_host(store, &host));
        // Kept: it gives a removal with no lock time to go wrong; nothing marks its wait.
        std::thread::sleep(std::time::Duration::from_millis(300));
        assert!(is_known() && !removal.is_finished(), "a run works");
        drop(run);
        removal.join().unwrap().unwrap();
    });
    assert!(!is_known());
    let record = begin(store).unwrap().unwrap();
    assert!(!record.knows(&host.daemon_id), "{record:?}");
}

/// Its descriptor can be the file that does not read for a moment.
#[test]
fn a_host_that_does_not_read_is_not_a_removed_one() {
    let root = with_a_new_key();
    let store = root.path();
    let host = host();
    write_descriptor(store, &host).unwrap();
    begin(store).unwrap();
    let file = store.join("peers").join(format!("{}.toml", host.daemon_id));
    std::fs::write(&file, "not TOML [").unwrap();
    let record = begin(store).unwrap().unwrap();
    assert!(record.hosts.contains_key(&host.daemon_id), "{record:?}");
    assert_eq!(record.forgotten().count(), 0, "{record:?}");

    std::fs::remove_file(&file).unwrap();
    let record = begin(store).unwrap().unwrap();
    assert_eq!(record.forgotten().count(), 1, "{record:?}");
}

/// `ralphy host add` signed in with the old key, and the pointer moved before it
/// wrote the host: nothing here signs in to that host.
#[test]
fn a_host_with_only_a_replaced_key_is_not_added() {
    let root = with_a_new_key();
    let store = root.path();
    let old = in_use(store).path;
    let record = Replacement::read(store).unwrap().unwrap();
    let host = host();
    let lines = || Some(HostLines::of(&host, false));
    generation::point_at(store, &record.generation()).unwrap();
    let why = write_host(store, &host, Some(&old), lines()).unwrap_err();
    assert!(why.to_string().contains("run this command again"), "{why}");
    assert!(!store.join("peers").exists());
    let record = Replacement::read(store).unwrap().unwrap();
    let forgotten: Vec<_> = record.forgotten().map(|host| &host.name).collect();
    assert_eq!(forgotten, [&host.name], "it can hold the old line");
}

fn host() -> PeerDescriptor {
    let d = crate::peer::DaemonDescription {
        daemon_id: Some("01ARZ3NDEKTSV4RRFFQ69G5FC0".to_owned()),
        name: Some("forge".to_owned()),
        avatar: Some("\u{1F419}".to_owned()),
        environment: "Linux".to_owned(),
        os: "linux".to_owned(),
        port: 7257,
        protocol_version: crate::peer::PEER_PROTOCOL_VERSION,
        require_token: true,
        autostart: true,
        running: true,
        open_consoles: Some(0),
        socket: None,
        token: Some("host-tok".to_owned()),
    };
    let mut host = crate::peer::paired_descriptor(&d, "forge", 7402, None).unwrap();
    host.tunnel.as_mut().unwrap().uses_peer_key = true;
    host
}

/// A host has the line of the new key, so no other key takes its place.
#[test]
fn a_new_key_that_a_host_has_is_not_made_again() {
    let root = with_a_new_key();
    let store = root.path();
    let mut record = Replacement::read(store).unwrap().unwrap();
    let lines = HostLines {
        name: "forge".to_owned(),
        proven: Some(0),
        old_line_removed: false,
        tried: 0,
        damaged: None,
    };
    record.hosts.insert("ID".to_owned(), lines);
    record.save(&KeyLock::take(store).unwrap()).unwrap();
    let kept = make_new_key(store, no_keygen).unwrap().expect("the key");
    std::fs::remove_file(&kept.path).unwrap();
    let why = make_new_key(store, no_keygen).unwrap_err().to_string();
    assert!(why.contains("is gone"), "{why}");
}
