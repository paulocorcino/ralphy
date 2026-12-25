//! The move up: a weak store key is replaced by a stronger one, and a stop at any point loses
//! nothing. The mechanism that works, `Fake`, is a system one of every platform.

use super::super::super::{ensure_store_key_with, open_after, token_waits};
use super::*;
use crate::sealed::ProtectionLevel::{OwnerOnly, System};

mod keychain;

const FAKE: &[Mechanism] = &[Mechanism::Fake];

/// A scene whose secrets are sealed with an owner-only store key, and whose daemon token was
/// replaced since.
fn weak_scene() -> Scene {
    let scene = Scene::new();
    assert_all_done(&scene.seal());
    super::super::super::token_replaced(&scene.store).unwrap();
    assert!(!token_waits(&scene.store).unwrap());
    scene
}

fn start(store: &Path, mechanisms: &[Mechanism], reached: &mut dyn FnMut()) -> FirstSealing {
    let host = Host {
        mechanisms,
        delete_old_telegram_config: &|_| Ok(()),
        in_settings: &[token_in_settings()],
        add_passphrase: &no_old_key,
    };
    run(store, &host, reached)
}

fn move_up(scene: &Scene) -> FirstSealing {
    start(&scene.store, FAKE, &mut || {})
}

/// Runs a move that is cut after `writes` writes, and says if it was cut.
fn stopped_after(scene: &Scene, writes: usize, look: &dyn Fn()) -> bool {
    stopped_under(scene, FAKE, writes, look)
}

fn stopped_under(scene: &Scene, mechanisms: &[Mechanism], writes: usize, look: &dyn Fn()) -> bool {
    let mut left = writes;
    std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
        start(&scene.store, mechanisms, &mut || {
            look();
            if left == 0 {
                std::panic::resume_unwind(Box::new("stopped"));
            }
            left -= 1;
        })
    }))
    .is_err()
}

fn assert_moved(scene: &Scene, result: &FirstSealing, when: &str) {
    assert!(matches!(result.level, Ok(System)), "{when}: {result:?}");
    assert!(result.closed.is_empty(), "{when}: {:?}", result.closed);
    assert!(result.undone.is_empty(), "{when}: {:?}", result.undone);
    let key = store_key::open(&scene.store).unwrap().unwrap();
    assert_eq!(key.mechanism(), Mechanism::Fake, "{when}");
    assert!(!scene.store.join("store-key.next").exists(), "{when}");
    for secret in every_secret() {
        let id = blob::key_id(&scene.file_of(&secret)).unwrap();
        assert_eq!(id, key.id(), "{when}: {secret}");
    }
    assert_every_value_opens(scene, when);
}

/// Changes the start of what the fake mechanism protected: the header still reads.
fn damage(path: &Path) {
    let file = std::fs::read(path).unwrap();
    let text = b"fake:";
    let at = file.windows(text.len()).position(|part| part == text);
    let mut changed = file;
    changed[at.expect("the file of a fake key")] ^= 1;
    std::fs::write(path, changed).unwrap();
}

/// A reader takes no lock: each stop point is looked at while the move holds it, and after the
/// cut.
#[test]
fn a_stopped_move_is_finished_later() {
    let mut stops = 0;
    loop {
        let scene = weak_scene();
        let when = format!("a stop after write {stops}");
        let look = || assert_every_value_opens(&scene, &when);
        let stopped = stopped_after(&scene, stops, &look);
        look();
        // A process that has none of the keys in memory reads the same.
        let copy = tempfile::tempdir().unwrap();
        for (path, bytes) in files_in(&scene.store) {
            let to = copy.path().join(path.strip_prefix(&scene.store).unwrap());
            std::fs::create_dir_all(to.parent().unwrap()).unwrap();
            std::fs::write(to, bytes).unwrap();
        }
        for secret in every_secret() {
            let value = open_sealed(copy.path(), &secret).unwrap().unwrap();
            assert_eq!(value.as_slice(), value_of(&secret).as_bytes(), "{when}");
        }
        // A write between the two starts goes under the key that is the store key then.
        let hash = Secret::PasswordHash;
        seal_owner_only(&scene.store, &hash, value_of(&hash).as_bytes()).unwrap();

        assert_moved(&scene, &move_up(&scene), &when);
        if !stopped {
            break;
        }
        stops += 1;
    }
    // The look at the store key, the new key, 16 secrets, the record and the last rename.
    assert_eq!(stops, 1 + 1 + 16 + 1 + 1);
}

/// The file is read before the last rename, and the store key after it.
#[test]
fn a_reader_that_the_move_passes_reads_again() {
    let scene = weak_scene();
    let secret = Secret::DeviceKey;
    let mut reads = 0;
    let value = open_after(&secret.path_in(&scene.store), &secret, &mut || {
        reads += 1;
        if reads == 1 {
            assert_moved(&scene, &move_up(&scene), "in the middle of a read");
        }
    });
    let value = value.unwrap().unwrap();
    assert_eq!(value.as_slice(), value_of(&secret).as_bytes());
    assert_eq!(reads, 2);
}

#[test]
fn only_a_weak_store_key_moves_up() {
    use Mechanism::{Dpapi, Fake, Keychain, Machine, OwnerOnly as Plain};
    let order = [Fake, Machine, Dpapi];
    assert_eq!(Plain.stronger(&order), Some(&order[..]));
    assert_eq!(Machine.stronger(&order), Some(&order[..1]));
    assert_eq!(Machine.stronger(&[Machine]), Some(&[][..]));
    assert_eq!(Dpapi.stronger(&order), None);
    assert_eq!(Keychain.stronger(&order), None);
    assert_eq!(Fake.stronger(&order), None);

    let scene = weak_scene();
    assert_moved(&scene, &move_up(&scene), "from owner-only");
    // One that is a system one stays, with a mechanism before it that works.
    let files = files_in(&scene.store);
    let again = start(&scene.store, &[Fake, Fake], &mut || {});
    assert!(matches!(again.level, Ok(System)));
    assert_eq!(files_in(&scene.store), files);
}

/// The new key does not open in memory, then it does not open from the disk.
#[test]
fn a_failed_check_leaves_the_store_as_it_was() {
    let scene = weak_scene();
    let files = files_in(&scene.store);
    let result = start(&scene.store, &[Mechanism::Unopenable], &mut || {});
    assert_all_done(&result);
    assert_eq!(files_in(&scene.store), files);

    let next = scene.store.join("store-key.next");
    let result = start(&scene.store, FAKE, &mut || {
        if next.exists() {
            damage(&next);
        }
    });
    assert!(matches!(result.level, Ok(OwnerOnly)));
    let undone = format!("{:?}", result.undone);
    assert!(
        undone.contains("the new store key does not open"),
        "{undone}"
    );
    assert_eq!(files_in(&scene.store), files);
}

/// The old value is in every copy made before the move, under the weak key.
#[test]
fn a_move_asks_for_a_new_daemon_token() {
    let scene = weak_scene();
    let next = scene.store.join("store-key.next");
    let mut waited_before_the_last_rename = false;
    let result = start(&scene.store, FAKE, &mut || {
        waited_before_the_last_rename |= next.exists() && token_waits(&scene.store).unwrap();
    });
    assert_moved(&scene, &result, "the move");
    assert!(waited_before_the_last_rename);
    assert_eq!(
        scene.record()["pending"],
        serde_json::json!(["daemon-token"])
    );
}

/// A file that is missed would be lost with the old key.
#[test]
fn a_folder_that_cannot_be_listed_stops_the_move() {
    let scene = weak_scene();
    let vaults = scene.store.join("vaults");
    std::fs::rename(&vaults, scene.root.path().join("away")).unwrap();
    std::fs::write(&vaults, "not a folder").unwrap();
    let files = files_in(&scene.store);
    let result = move_up(&scene);
    assert!(matches!(result.level, Ok(OwnerOnly)));
    let undone = format!("{:?}", result.undone);
    assert!(undone.contains("listing "), "{undone}");
    assert_eq!(files_in(&scene.store), files);
}

/// The old key does not open them either, so they stop nothing.
#[test]
fn a_secret_that_never_opens_is_left_as_it_is() {
    let scene = weak_scene();
    let other = tempfile::tempdir().unwrap();
    ensure_store_key_with(other.path(), &[]).unwrap();
    seal_owner_only(other.path(), &Secret::TotpSeed, b"a seed").unwrap();
    let of_another_key = std::fs::read(Secret::TotpSeed.path_in(other.path())).unwrap();
    let mut damaged = scene.file_of(&Secret::DeviceKey);
    *damaged.last_mut().unwrap() ^= 1;
    let closed = [
        (Secret::TotpSeed, of_another_key),
        (Secret::DeviceKey, damaged),
    ];
    for (secret, file) in &closed {
        std::fs::write(secret.path_in(&scene.store), file).unwrap();
    }
    let result = move_up(&scene);
    assert!(matches!(result.level, Ok(System)), "{result:?}");
    for (secret, file) in &closed {
        assert_eq!(&scene.file_of(secret), file);
    }
    let token = open_sealed(&scene.store, &Secret::DaemonToken).unwrap();
    assert!(token.is_some());
}

#[test]
fn a_next_key_that_does_not_open_is_deleted_when_no_file_names_it() {
    let scene = weak_scene();
    let next = scene.store.join("store-key.next");
    // The look at the store key, then the new key.
    assert!(stopped_after(&scene, 1, &|| {}));
    damage(&next);
    assert_every_value_opens(&scene, "with a next key that does not open");
    // Its mechanism failed at this start, which does not ask it for another key.
    assert_all_done(&move_up(&scene));
    assert!(!next.exists());
    assert_moved(&scene, &move_up(&scene), "a new move");

    // One that a file names stays, and the rest works on with the old key.
    let scene = weak_scene();
    let next = scene.store.join("store-key.next");
    assert!(stopped_after(&scene, 2, &|| {}));
    damage(&next);
    let files = files_in(&scene.store);
    let result = move_up(&scene);
    assert!(matches!(result.level, Ok(OwnerOnly)));
    let undone = format!("{:?}", result.undone);
    let named = "the file store-key.next does not open, and the daemon token needs it";
    assert!(undone.contains(named), "{undone}");
    assert_eq!(files_in(&scene.store), files);
    let error = open_sealed(&scene.store, &Secret::DaemonToken).unwrap_err();
    assert!(matches!(error.reason, Reason::NextStoreKey(_)), "{error}");
    let advice = error.advice();
    assert!(
        advice.contains("in the file store-key.next, does not open"),
        "{advice}"
    );
    let device_key = open_sealed(&scene.store, &Secret::DeviceKey).unwrap();
    assert!(device_key.is_some());

    // One whose header does not read can be the key of any file that names another key.
    std::fs::write(&next, "no header").unwrap();
    let undone = format!("{:?}", move_up(&scene).undone);
    assert!(undone.contains(named), "{undone}");
    assert!(next.exists());
}

/// A new key in its place would lose the files that it sealed.
#[test]
fn a_next_key_that_cannot_be_read_is_not_absent() {
    let scene = weak_scene();
    let next = scene.store.join("store-key.next");
    // The look at the store key, the new key, then the daemon token.
    assert!(stopped_after(&scene, 2, &|| {}));
    let away = scene.root.path().join("away");
    std::fs::rename(&next, &away).unwrap();
    std::fs::create_dir(&next).unwrap();
    let files = files_in(&scene.store);
    let result = move_up(&scene);
    assert!(matches!(result.level, Ok(OwnerOnly)));
    let undone = format!("{:?}", result.undone);
    assert!(undone.contains("reading "), "{undone}");
    assert_eq!(files_in(&scene.store), files);

    std::fs::remove_dir(&next).unwrap();
    std::fs::rename(&away, &next).unwrap();
    assert_moved(&scene, &move_up(&scene), "with the key again");
}

/// A newer Ralphy can open it with the old key.
#[test]
fn a_file_of_a_newer_format_stops_the_move() {
    let scene = weak_scene();
    let path = Secret::TotpSeed.path_in(&scene.store);
    let known = std::fs::read(&path).unwrap();
    std::fs::write(&path, "RALPHY-SEALED 2\nbytes of a newer version").unwrap();
    let files = files_in(&scene.store);
    let result = move_up(&scene);
    assert!(matches!(result.level, Ok(OwnerOnly)));
    let undone = format!("{:?}", result.undone);
    assert!(undone.contains("a format that this version"), "{undone}");
    assert_eq!(files_in(&scene.store), files);

    std::fs::write(&path, known).unwrap();
    assert_moved(&scene, &move_up(&scene), "with the known format");
}

/// It can be a file that the next key sealed: its header does not say so to this version.
#[test]
fn a_next_key_stays_while_a_file_of_a_newer_format_is_there() {
    let scene = weak_scene();
    let next = scene.store.join("store-key.next");
    // The look at the store key, then the new key.
    assert!(stopped_after(&scene, 1, &|| {}));
    damage(&next);
    let path = Secret::TotpSeed.path_in(&scene.store);
    let known = std::fs::read(&path).unwrap();
    std::fs::write(&path, "RALPHY-SEALED 2\nbytes of a newer version").unwrap();
    let files = files_in(&scene.store);
    let undone = format!("{:?}", move_up(&scene).undone);
    let named = "store-key.next does not open, and the authenticator seed needs it";
    assert!(undone.contains(named), "{undone}");
    assert_eq!(files_in(&scene.store), files);

    std::fs::write(&path, known).unwrap();
    assert_all_done(&move_up(&scene));
    assert!(!next.exists());
}

/// An older version sets a vault identity aside with no lock.
#[test]
fn a_file_that_is_renamed_during_the_move_is_not_lost() {
    let scene = weak_scene();
    let identity = Secret::VaultIdentity {
        id: "b2".to_owned(),
    };
    let aside = Secret::OldVaultIdentity {
        id: "b2".to_owned(),
    };
    // The look at the store key, the new key, then the first secret: all of them were read then.
    let mut writes = 0;
    let result = start(&scene.store, FAKE, &mut || {
        writes += 1;
        if writes == 3 {
            let (from, to) = (identity.path_in(&scene.store), aside.path_in(&scene.store));
            std::fs::rename(from, to).unwrap();
        }
    });
    assert_moved(&scene, &result, "with a rename");
    let kept = open_sealed(&scene.store, &aside).unwrap().unwrap();
    assert_eq!(kept.as_slice(), value_of(&identity).as_bytes());
}

/// One byte of an owner-only key changed: nothing in its file says so, and a backup repairs it.
#[test]
fn a_store_key_that_opens_no_secret_does_not_move() {
    let scene = weak_scene();
    let path = scene.store.join("store-key");
    let good = std::fs::read(&path).unwrap();
    let mut changed = good.clone();
    *changed.last_mut().unwrap() ^= 1;
    std::fs::write(&path, changed).unwrap();
    let files = files_in(&scene.store);
    let result = move_up(&scene);
    assert!(matches!(result.level, Ok(OwnerOnly)));
    let undone = format!("{:?}", result.undone);
    assert!(undone.contains("the key itself can be damaged"), "{undone}");
    assert_eq!(files_in(&scene.store), files);

    std::fs::write(&path, good).unwrap();
    assert_moved(&scene, &move_up(&scene), "with the backup");
}
