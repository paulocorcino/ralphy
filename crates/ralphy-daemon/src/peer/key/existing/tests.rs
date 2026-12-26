use std::sync::mpsc;
use std::time::Duration;

use super::super::replacement::Replacement;
use super::super::tests::{encrypted, no_keygen, private, private_of, write_key, PUBLIC};
use super::super::{current_key_path, ensure_peer_key, PeerKey};
use super::*;

const NAMED: &str = "0011223344556677";

/// A sealed store with the key of an older version.
fn old_store() -> tempfile::TempDir {
    let root = tempfile::tempdir().unwrap();
    make_old(root.path(), "none");
    root
}

fn make_old(store: &Path, cipher: &str) {
    std::fs::create_dir_all(store.join("ssh")).unwrap();
    sealed::ensure_store_key(store).unwrap();
    write_key(&key_path_in(store), cipher).unwrap();
}

/// What the first sealing does for the peer key.
fn start(store: &Path, add: AddPassphrase<'_>, reached: &mut dyn FnMut()) -> Result<()> {
    let Some(key) = lock_for_work(store)? else {
        return Ok(());
    };
    let lock = StoreLock::take(store).unwrap();
    let mut undone = key.sweep(&lock);
    undone.extend(key.encrypt_existing(&lock, add, reached).err());
    undone.into_iter().next().map_or(Ok(()), Err)
}

fn no_stop() {}

fn in_use(store: &Path) -> PeerKey {
    current_key(store).unwrap().expect("a key in use")
}

fn is_old(store: &Path) -> bool {
    current_key_path(store).unwrap() == Some(key_path_in(store))
}

/// The files of the peer key, with no lock file.
fn files(store: &Path) -> Vec<String> {
    let mut names: Vec<_> = std::fs::read_dir(store.join("ssh"))
        .unwrap()
        .map(|item| item.unwrap().file_name().into_string().unwrap())
        .filter(|name| name != "peer-key.lock")
        .collect();
    names.sort();
    names
}

fn assert_no_key_in_clear(store: &Path, when: &str) {
    for name in files(store) {
        let file = std::fs::read(store.join("ssh").join(&name)).unwrap();
        assert_ne!(file, private("none").as_bytes(), "{when}: {name}");
    }
}

/// The start is cut after each of its writes in turn, as a daemon that is
/// killed there; then `ssh-keygen` fails in each way it can.
#[test]
fn a_failed_encryption_keeps_the_old_key() {
    let mut stops = 0;
    loop {
        let root = old_store();
        let store = root.path();
        let mut left = stops;
        let stopped = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
            start(store, &encrypted, &mut || {
                if left == 0 {
                    std::panic::resume_unwind(Box::new("stopped"));
                }
                left -= 1;
            })
        }))
        .is_err();
        let when = format!("a stop after write {stops}");
        let key = in_use(store);
        assert_eq!(key.public_line, PUBLIC.trim(), "{when}");
        assert_eq!(key.passphrase.is_none(), is_old(store), "{when}");
        start(store, &encrypted, &mut no_stop).expect(&when);
        assert_no_key_in_clear(store, &when);
        assert!(in_use(store).passphrase.is_some(), "{when}");
        if !stopped {
            break;
        }
        stops += 1;
    }
    // The passphrase, the copy, its encryption, its public half, the record, the
    // pointer.
    assert!(stops >= 6, "{stops}");

    let fails = |_: &NewKey<'_>| anyhow::bail!("the disk is full");
    let silent = |_: &NewKey<'_>| Ok(());
    let another = |key: &NewKey<'_>| {
        let text = private_of(b"OTHER", "aes256-ctr");
        Ok(std::fs::write(key.path, text)?)
    };
    let cases: [(AddPassphrase<'_>, &str); 3] = [
        (&fails, "the disk is full"),
        (&silent, "has no passphrase"),
        (&another, "do not match"),
    ];
    for (add, why) in cases {
        let root = old_store();
        let error = start(root.path(), add, &mut no_stop).unwrap_err();
        assert!(format!("{error:#}").contains(why), "{error:#}");
        assert!(is_old(root.path()), "{why}");
        assert_eq!(files(root.path()), ["peer_ed25519", "peer_ed25519.pub"]);
    }
}

#[test]
fn the_plain_key_goes_after_the_pointer() {
    let root = old_store();
    let store = root.path();
    let old = key_path_in(store);
    let mut deleted = 0;
    start(store, &encrypted, &mut || {
        let gone = !old.exists() || !generation::public_path(&old).exists();
        if gone {
            deleted += 1;
            assert!(!is_old(store) && in_use(store).path.exists());
        }
    })
    .unwrap();
    assert_eq!(deleted, 2, "the key and its public half");
    assert!(!old.exists() && !generation::public_path(&old).exists());
}

/// A start that stopped after the pointer moved, and a passphrase that does not
/// open at the next one: the old key is then the only key that opens.
#[test]
fn the_old_key_stays_when_the_new_passphrase_does_not_open() {
    let root = old_store();
    let store = root.path();
    let mut left = 5;
    std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
        start(store, &encrypted, &mut || {
            if left == 0 {
                std::panic::resume_unwind(Box::new("stopped"));
            }
            left -= 1;
        })
    }))
    .unwrap_err();
    assert!(!is_old(store) && key_path_in(store).exists());
    let mut passphrase = in_use(store).path.into_os_string();
    passphrase.push(".passphrase");
    std::fs::write(passphrase, b"RALPHY-SEALED 1\n").unwrap();
    let why = start(store, &no_keygen, &mut no_stop).unwrap_err();
    assert!(format!("{why:#}").contains("is not deleted"), "{why:#}");
    let old = std::fs::read_to_string(key_path_in(store)).unwrap();
    assert_eq!(old, private("none"));
}

/// An older version that ran again after the first sealing made it.
#[test]
fn another_key_beside_the_one_in_use_stays() {
    let root = old_store();
    let store = root.path();
    start(store, &encrypted, &mut no_stop).unwrap();
    let old = key_path_in(store);
    let another = private_of(b"OTHER", "none");
    std::fs::write(&old, &another).unwrap();
    let why = start(store, &no_keygen, &mut no_stop).unwrap_err();
    assert!(format!("{why:#}").contains("is another key"), "{why:#}");
    assert_eq!(std::fs::read_to_string(&old).unwrap(), another);
    assert!(!is_old(store));
    let said = key_in_clear(store).unwrap().expect("a key in clear");
    assert!(said.contains(&old.display().to_string()), "{said}");
    std::fs::remove_file(&old).unwrap();
    assert_eq!(key_in_clear(store).unwrap(), None);
}

#[test]
fn a_key_with_a_passphrase_is_left_alone() {
    let root = tempfile::tempdir().unwrap();
    make_old(root.path(), "aes256-ctr");
    let why = start(root.path(), &no_keygen, &mut no_stop).unwrap_err();
    let why = format!("{why:#}");
    assert!(
        why.contains("peer_ed25519 already has a passphrase"),
        "{why}"
    );
    assert_eq!(files(root.path()), ["peer_ed25519", "peer_ed25519.pub"]);
    let file = std::fs::read_to_string(key_path_in(root.path())).unwrap();
    assert_eq!(file, private("aes256-ctr"));
    assert!(is_old(root.path()));
}

#[test]
fn a_missing_public_half_comes_from_the_key() {
    let root = old_store();
    let store = root.path();
    std::fs::remove_file(generation::public_path(&key_path_in(store))).unwrap();
    let line = "ssh-ed25519 UEVFUg== ralphy-peer";
    assert_eq!(in_use(store).public_line, line);
    start(store, &encrypted, &mut no_stop).unwrap();
    let public = generation::public_path(&in_use(store).path);
    assert_eq!(std::fs::read_to_string(public).unwrap().trim(), line);
}

#[test]
fn a_path_that_ssh_cuts_gets_no_encrypted_key() {
    for (bytes, fits) in [(100, true), (101, false)] {
        let path = PathBuf::from("k".repeat(bytes));
        assert_eq!(generation::ensure_ssh_can_name(&path).is_ok(), fits);
    }

    let root = tempfile::tempdir().unwrap();
    let store = root.path().join("s".repeat(90));
    let none: [String; 0] = [];
    let added = ensure_peer_key(&store, no_keygen).unwrap_err();
    assert_eq!(files(&store), none);

    make_old(&store, "none");
    let sealing = start(&store, &no_keygen, &mut no_stop).unwrap_err();
    for why in [added, sealing] {
        let why = format!("{why:#}");
        assert!(
            why.contains("Use a shorter path for the Ralphy store"),
            "{why}"
        );
    }
    let why = key_in_clear(&store).unwrap().expect("a reason");
    assert!(why.contains("Use a shorter path"), "{why}");
    assert!(is_old(&store) && in_use(&store).passphrase.is_none());
    assert_eq!(files(&store), ["peer_ed25519", "peer_ed25519.pub"]);
}

#[test]
fn a_generation_that_no_pointer_names_is_deleted() {
    let root = tempfile::tempdir().unwrap();
    let store = root.path();
    std::fs::create_dir(store.join("ssh")).unwrap();
    let pointer = store.join("ssh").join("peer-key.json");
    let of = |id: &str| ["", ".passphrase", ".pub"].map(|end| format!("peer_ed25519.{id}{end}"));
    let near = ["peer_ed25519.notes", "peer_ed25519.pub.bak", "id_ed25519"].map(str::to_owned);
    // A stop can leave one file of a generation.
    let unnamed = [
        "peer_ed25519.8899aabbccddeef0",
        "peer_ed25519.8899aabbccddeef1.pub",
        "peer_ed25519.8899aabbccddeef2.passphrase",
    ]
    .map(str::to_owned);
    for name in of(NAMED).iter().chain(&unnamed).chain(&near) {
        std::fs::write(store.join("ssh").join(name), "a key").unwrap();
    }
    std::fs::write(&pointer, "not JSON").unwrap();
    assert!(start(store, &no_keygen, &mut no_stop).is_err());
    assert_eq!(files(store).len(), 10, "{:?}", files(store));

    let text = format!(r#"{{"version":1,"current":"{NAMED}"}}"#);
    std::fs::write(&pointer, text).unwrap();
    start(store, &no_keygen, &mut no_stop).unwrap();
    let mut left = [&of(NAMED)[..], &near[..], &["peer-key.json".to_owned()]].concat();
    left.sort();
    assert_eq!(files(store), left);
}

/// The pointer is lost, or an older one came back from a backup: one of the
/// files can be the only key.
#[test]
fn a_lost_pointer_deletes_no_key() {
    let root = old_store();
    let store = root.path();
    start(store, &encrypted, &mut no_stop).unwrap();
    let pointer = generation::pointer_path(store);
    let assert_kept = |count: usize| {
        let before = files(store);
        assert_eq!(before.len(), count, "{before:?}");
        let why = start(store, &no_keygen, &mut no_stop).unwrap_err();
        let why = format!("{why:#}");
        assert!(
            why.contains("peer-key.json is missing, or it names"),
            "{why}"
        );
        assert_eq!(files(store), before);
    };
    let of_another = format!(r#"{{"version":1,"current":"{NAMED}"}}"#);
    std::fs::write(&pointer, of_another).unwrap();
    assert_kept(5);
    std::fs::remove_file(&pointer).unwrap();
    assert_kept(4);
}

/// A copy of the old key file signs in to every host, so the record of a replacement
/// is there before the pointer moves: a stop right after it loses nothing.
#[test]
fn the_first_sealing_asks_for_a_new_key() {
    let root = old_store();
    let store = root.path();
    let mut moved = false;
    start(store, &encrypted, &mut || {
        if !is_old(store) && !moved {
            moved = true;
            let record = Replacement::read(store).unwrap().expect("a record");
            assert!(!record.new_key_in_use(store).unwrap(), "another key");
        }
    })
    .unwrap();
    assert!(moved);
    let asked = Replacement::read(store).unwrap();
    start(store, &no_keygen, &mut no_stop).unwrap();
    assert_eq!(Replacement::read(store).unwrap(), asked);

    // A record that cannot be written leaves the old key in use.
    let root = old_store();
    let store = root.path();
    let record = store.join("ssh").join("peer-key-replacement.json");
    let blocks = |key: &NewKey<'_>| {
        std::fs::create_dir(&record)?;
        encrypted(key)
    };
    let why = start(store, &blocks, &mut no_stop).unwrap_err();
    assert!(
        format!("{why:#}").contains("peer-key-replacement.json"),
        "{why:#}"
    );
    assert!(is_old(store) && in_use(store).passphrase.is_none());
}

/// `ralphy daemon restart` gives the start 10 s.
#[test]
fn a_start_does_not_wait_long_for_host_add() {
    let root = old_store();
    let held = KeyLock::take(root.path()).unwrap();
    let begun = std::time::Instant::now();
    let why = lock_for_work(root.path()).err().expect("a held lock");
    assert!(begun.elapsed() < Duration::from_secs(5));
    assert!(why.to_string().contains("another command"), "{why}");
    drop(held);
    assert!(lock_for_work(root.path()).unwrap().is_some());
}

/// `ralphy host add` holds the key lock while it takes the store lock. The start
/// waits for it, and then its key has a pointer.
#[test]
fn a_start_waits_for_a_key_that_host_add_makes() {
    let root = tempfile::tempdir().unwrap();
    let store = root.path();
    let (making, made) = mpsc::channel();
    let slow = move |key: &NewKey<'_>| {
        making.send(()).unwrap();
        std::thread::sleep(Duration::from_millis(300));
        encrypted(key)
    };
    std::thread::scope(|scope| {
        let host_add = scope.spawn(|| ensure_peer_key(store, slow).unwrap());
        made.recv().unwrap();
        start(store, &no_keygen, &mut no_stop).unwrap();
        assert_eq!(host_add.join().unwrap(), in_use(store));
    });
}
