use std::path::Path;

use super::*;
use crate::sealed::first::{run, Host};
use crate::sealed::mechanism::{without_a_lasting_item, Mechanism};
use crate::sealed::{
    ensure_store_key_with, forget_store_key, open_sealed, seal_owner_only, ProtectionLevel, Secret,
};

const KEYCHAIN: &[Mechanism] = &[Mechanism::Keychain];
const HEADER: &[u8] = b"RALPHY-STORE-KEY 1 keychain\n";

/// The keychain of a test: on a Mac the one of the account, with a service of its own; in memory
/// elsewhere.
fn keychain() -> Option<fake::Installed> {
    (!cfg!(target_os = "macos")).then(fake::install)
}

/// Deletes the item of the store at the end of a test, also of one that fails.
struct Cleaned<'a>(&'a Path);

impl Drop for Cleaned<'_> {
    fn drop(&mut self) {
        if let Err(e) = forget_store_key(self.0) {
            eprintln!("the item of the test stays: {e:#}");
        }
    }
}

/// A copy of the files of `store`: no key of it is in memory.
fn copy_of(store: &Path) -> tempfile::TempDir {
    let copy = tempfile::tempdir().unwrap();
    for name in ["store-key", "daemon-token"] {
        std::fs::copy(store.join(name), copy.path().join(name)).unwrap();
    }
    copy
}

/// On a Mac these are the real calls, in the session that runs the tests.
#[test]
fn the_keychain_keeps_the_store_key() {
    let _keychain = keychain();
    let store = tempfile::tempdir().unwrap();
    let _cleaned = Cleaned(store.path());
    let level = ensure_store_key_with(store.path(), KEYCHAIN).unwrap();
    assert_eq!(
        level,
        ProtectionLevel::System,
        "the login keychain refused the item"
    );
    seal_owner_only(store.path(), &Secret::DaemonToken, b"a token").unwrap();

    // The file has the header and the id of the key, and nothing more.
    let file = std::fs::read(store.path().join("store-key")).unwrap();
    let id = KeyId::try_from(file.strip_prefix(HEADER).unwrap()).unwrap();
    let account = account_of(id);
    assert_eq!(read(&account).unwrap().len(), 32);
    let copy = copy_of(store.path());
    let opened = open_sealed(copy.path(), &Secret::DaemonToken).unwrap();
    assert_eq!(opened.unwrap().as_slice(), b"a token");

    // An item is never replaced.
    assert_eq!(add(&account, b"another key"), Err(EXISTS_ALREADY));
    assert_eq!(read(&account).unwrap().len(), 32);

    forget_store_key(store.path()).unwrap();
    assert_eq!(read(&account).unwrap_err(), NOT_FOUND);
    forget_store_key(store.path()).unwrap();

    // A store with an owner-only key moves up to an item.
    let weak = tempfile::tempdir().unwrap();
    let _cleaned = Cleaned(weak.path());
    ensure_store_key_with(weak.path(), &[]).unwrap();
    seal_owner_only(weak.path(), &Secret::DaemonToken, b"a token").unwrap();
    let host = Host {
        mechanisms: KEYCHAIN,
        delete_old_telegram_config: &|_| Ok(()),
        in_settings: &[],
        add_passphrase: &|_| Ok(()),
    };
    let moved = run(weak.path(), &host, &mut || {});
    assert_eq!(moved.level.unwrap(), ProtectionLevel::System);
    assert!(moved.undone.is_empty(), "{:?}", moved.undone);
    let copy = copy_of(weak.path());
    let opened = open_sealed(copy.path(), &Secret::DaemonToken).unwrap();
    assert_eq!(opened.unwrap().as_slice(), b"a token");
}

#[test]
fn a_locked_keychain_is_a_named_reason() {
    let keychain = fake::install();
    let store = tempfile::tempdir().unwrap();
    ensure_store_key_with(store.path(), KEYCHAIN).unwrap();
    seal_owner_only(store.path(), &Secret::DaemonToken, b"a token").unwrap();
    for (status, named) in [
        (-25293, "the login keychain is locked, or it refuses Ralphy"),
        (-25308, "this session cannot use it, as a session over SSH"),
        (-25300, "has no item for it"),
        (-25294, "this account has no login keychain"),
        (-25307, "this account has no login keychain"),
        (-4, "only the Mac account that made it opens it"),
        (-67671, "gave the error -67671"),
    ] {
        keychain.close(Some(status));
        // The key is not in memory, and nothing makes another one in its place.
        let copy = copy_of(store.path());
        let error = open_sealed(copy.path(), &Secret::DaemonToken).unwrap_err();
        let advice = error.advice();
        assert!(advice.contains(named), "{status}: {advice}");
        assert_eq!(
            advice.contains("unlock it"),
            matches!(status, -25293 | -25308),
            "{advice}"
        );
        assert!(advice.contains("start the daemon again"), "{advice}");
        assert!(ensure_store_key_with(copy.path(), KEYCHAIN).is_err());
    }
    keychain.close(None);
    assert_eq!(keychain.accounts().len(), 1);
}

/// A closed keychain at the first start leaves a store that opens, for the move up to take.
#[test]
fn a_keychain_that_refuses_leaves_no_item_and_an_owner_only_key() {
    let keychain = fake::install();
    for closed in [true, false] {
        let store = tempfile::tempdir().unwrap();
        if closed {
            keychain.close(Some(NO_INTERACTION));
        } else {
            keychain.close(None);
            keychain.make_unreadable(Some(REFUSED));
        }
        let level = ensure_store_key_with(store.path(), KEYCHAIN).unwrap();
        assert_eq!(level, ProtectionLevel::OwnerOnly);
        assert_eq!(keychain.accounts(), Vec::<String>::new());
    }
}

#[test]
fn a_store_key_that_is_not_written_leaves_no_item() {
    let keychain = fake::install();
    let store = tempfile::tempdir().unwrap();
    let new = crate::sealed::store_key::NewKey::under(KEYCHAIN, None).unwrap();
    let mut new = new.expect("a key in the fake keychain");
    assert_eq!(keychain.accounts().len(), 1);
    let no_folder = store.path().join("a file");
    std::fs::write(&no_folder, "").unwrap();
    assert!(new.write(&store.path().join("a file/store-key")).is_err());
    drop(new);
    assert_eq!(keychain.accounts(), Vec::<String>::new());
}

/// The system deletes the store, and nothing would delete its item. The stores of the other
/// tests are such stores: they never reach the keychain of the person.
#[test]
fn a_store_in_a_temporary_folder_has_no_item() {
    let order = [Mechanism::Keychain, Mechanism::Machine];
    let store = tempfile::tempdir().unwrap();
    let resolved = std::fs::canonicalize(store.path()).unwrap();
    for store in [store.path(), &resolved, &store.path().join("not yet")] {
        let left = without_a_lasting_item(&order, store);
        assert_eq!(left, [Mechanism::Machine], "{}", store.display());
    }
    let lasting = Path::new(env!("CARGO_MANIFEST_DIR"));
    assert_eq!(without_a_lasting_item(&order, lasting), order);
    let later = [Mechanism::Machine];
    assert_eq!(without_a_lasting_item(&later, store.path()), later);
}
