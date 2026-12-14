//! The contract every storage adapter keeps: one function per rule, each one panics
//! when the adapter breaks it. An adapter's tests call [`run_all`].

use crate::{CloudStorage, Connection, Key, Meta, Space, StorageError};

fn space() -> Space {
    Space::new("contract").expect("the contract space name is valid")
}

fn key(path: &str) -> Key {
    Key::new(path).expect("every contract key is valid")
}

/// Connects the adapter, then checks every rule below on it.
///
/// # Panics
/// When the adapter breaks a rule.
pub fn run_all(storage: &dyn CloudStorage) {
    let connection = storage.connect();
    assert!(
        matches!(connection, Ok(Connection::Connected { .. })),
        "connect did not connect: {connection:?}"
    );
    layout_exists_after_the_first_create(storage);
    create_then_get_gives_the_bytes(storage);
    create_never_overwrites(storage);
    list_returns_the_prefix_sorted(storage);
    stat_of_a_missing_key_is_none(storage);
    delete_then_get_is_not_found(storage);
}

/// # Panics
/// When the adapter breaks this rule.
pub fn create_then_get_gives_the_bytes(storage: &dyn CloudStorage) {
    let k = key("get/a.vault");
    let created = storage.create(&space(), &k, b"sealed", &Meta::default());
    assert!(created.is_ok(), "create failed: {created:?}");
    assert_eq!(storage.get(&space(), &k), Ok(b"sealed".to_vec()));
}

/// # Panics
/// When the adapter breaks this rule.
pub fn create_never_overwrites(storage: &dyn CloudStorage) {
    let k = key("once/a.vault");
    let first = storage.create(&space(), &k, b"first", &Meta::default());
    assert!(first.is_ok(), "create failed: {first:?}");
    let second = storage.create(&space(), &k, b"second", &Meta::default());
    assert!(
        matches!(second, Err(StorageError::Refused(_))),
        "second create: {second:?}"
    );
    assert_eq!(storage.get(&space(), &k), Ok(b"first".to_vec()));
}

/// # Panics
/// When the adapter breaks this rule.
pub fn list_returns_the_prefix_sorted(storage: &dyn CloudStorage) {
    for path in ["list/b.json", "list/a.json", "other/a.json"] {
        let created = storage.create(&space(), &key(path), b"{}", &Meta::default());
        assert!(created.is_ok(), "create {path} failed: {created:?}");
    }
    let listed = storage.list(&space(), "list/");
    let keys: Vec<String> = listed
        .iter()
        .flatten()
        .map(|o| o.key.as_str().to_owned())
        .collect();
    assert_eq!(keys, ["list/a.json", "list/b.json"], "list gave {listed:?}");
}

/// # Panics
/// When the adapter breaks this rule.
pub fn stat_of_a_missing_key_is_none(storage: &dyn CloudStorage) {
    assert_eq!(storage.stat(&space(), &key("missing/a.vault")), Ok(None));
}

/// # Panics
/// When the adapter breaks this rule.
pub fn delete_then_get_is_not_found(storage: &dyn CloudStorage) {
    let k = key("delete/a.vault");
    let created = storage.create(&space(), &k, b"gone", &Meta::default());
    assert!(created.is_ok(), "create failed: {created:?}");
    assert_eq!(storage.delete(&space(), &k), Ok(()));
    assert_eq!(storage.get(&space(), &k), Err(StorageError::NotFound));
}

/// # Panics
/// When the adapter breaks this rule.
pub fn layout_exists_after_the_first_create(storage: &dyn CloudStorage) {
    let created = storage.create(&space(), &key("layout/a.vault"), b"x", &Meta::default());
    assert!(created.is_ok(), "create failed: {created:?}");
    let layout = storage.stat(&Space::root(), &Key::layout());
    assert!(
        matches!(layout, Ok(Some(_))),
        "no layout.json after a create: {layout:?}"
    );
}
