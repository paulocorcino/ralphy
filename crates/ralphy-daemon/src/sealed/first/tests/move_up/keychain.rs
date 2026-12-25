//! The items that a move up to the login keychain makes: one that no file needs is deleted.

use super::*;
use crate::sealed::mechanism::keychain::fake;
use crate::sealed::{forget_store_key, open_sealed};

const KEYCHAIN: &[Mechanism] = &[Mechanism::Keychain];
const LOCKED: i32 = -25308;

fn no_item() -> Vec<String> {
    Vec::new()
}

/// Changes the id in the key file: it then names an item that does not exist.
fn damage_the_id(path: &Path) {
    let mut file = std::fs::read(path).unwrap();
    *file.last_mut().unwrap() ^= 1;
    std::fs::write(path, file).unwrap();
}

#[test]
fn a_move_that_fails_leaves_no_item() {
    let keychain = fake::install();
    // The new key does not open from the disk.
    let scene = weak_scene();
    let next = scene.store.join("store-key.next");
    let result = start(&scene.store, KEYCHAIN, &mut || {
        if next.exists() {
            damage_the_id(&next);
        }
    });
    assert!(matches!(result.level, Ok(OwnerOnly)));
    let undone = format!("{:?}", result.undone);
    assert!(undone.contains("new store key does not open"), "{undone}");
    assert!(!next.exists());
    assert_eq!(keychain.accounts(), no_item());

    // A secret stops the move before the new key is written.
    let path = Secret::TotpSeed.path_in(&scene.store);
    std::fs::write(&path, "RALPHY-SEALED 2\nbytes of a newer version").unwrap();
    let result = start(&scene.store, KEYCHAIN, &mut || {});
    assert_eq!(result.undone.len(), 1, "{:?}", result.undone);
    assert_eq!(keychain.accounts(), no_item());
}

#[test]
fn a_stopped_move_that_is_dropped_takes_its_item() {
    let keychain = fake::install();
    let scene = weak_scene();
    let next = scene.store.join("store-key.next");
    // The look at the store key, then the new key.
    assert!(stopped_under(&scene, KEYCHAIN, 1, &|| {}));
    assert!(next.exists());
    assert_eq!(keychain.accounts().len(), 1);

    // A new process that finds the keychain locked: the item cannot go, so its file stays.
    let store = scene.root.path().join("the next process");
    std::fs::rename(&scene.store, &store).unwrap();
    keychain.close(Some(LOCKED));
    let result = start(&store, KEYCHAIN, &mut || {});
    let undone = format!("{:?}", result.undone);
    assert!(
        undone.contains("deleting the store key from the system: the login keychain is locked"),
        "{undone}"
    );
    assert!(store.join("store-key.next").exists());

    keychain.close(None);
    let result = start(&store, KEYCHAIN, &mut || {});
    assert!(result.undone.is_empty(), "{:?}", result.undone);
    assert!(!store.join("store-key.next").exists());
    assert_eq!(keychain.accounts(), no_item());
}

#[test]
fn the_purge_forgets_both_keys() {
    let keychain = fake::install();
    let store = tempfile::tempdir().unwrap();
    let other = tempfile::tempdir().unwrap();
    for folder in [store.path(), other.path()] {
        ensure_store_key_with(folder, KEYCHAIN).unwrap();
    }
    let next = store.path().join("store-key.next");
    std::fs::copy(other.path().join("store-key"), next).unwrap();
    assert_eq!(keychain.accounts().len(), 2);

    keychain.close(Some(LOCKED));
    let refused = forget_store_key(store.path()).unwrap_err().to_string();
    assert!(
        refused.contains("the login keychain is locked"),
        "{refused}"
    );
    keychain.close(None);
    forget_store_key(store.path()).unwrap();
    assert_eq!(keychain.accounts(), no_item());

    // The other mechanisms keep nothing outside the file.
    let plain = weak_scene();
    forget_store_key(&plain.store).unwrap();
    let token = open_sealed(&plain.store, &Secret::DaemonToken).unwrap();
    assert!(token.is_some());
}
