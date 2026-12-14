use crate::{contract, CloudStorage, InMemory, Key, Space, StorageError};

fn connected() -> InMemory {
    let storage = InMemory::new();
    assert!(storage.connect().is_ok());
    storage
}

#[test]
fn the_contract_holds_for_the_in_memory_adapter() {
    contract::run_all(&InMemory::new());
}

#[test]
fn create_never_overwrites() {
    contract::create_never_overwrites(&connected());
}

#[test]
fn a_name_outside_the_allowed_segments_is_refused() {
    assert!(matches!(
        Space::new("Vaults"),
        Err(StorageError::Refused(_))
    ));
    assert!(matches!(
        Key::new("a/../b.vault"),
        Err(StorageError::Refused(_))
    ));
    assert!(Space::new("vaults").is_ok());
    assert!(Key::new("a1/versions/b-2.vault").is_ok());
}

#[test]
fn a_version_key_has_the_time_the_host_and_a_random_part() {
    let utc: jiff::Timestamp = "2026-12-13T10:15:00Z".parse().expect("a valid timestamp");
    let key = Key::version("copy-1", utc, "My_Host", 0x0a1b_2c3d);
    assert_eq!(
        key.as_ref().map(Key::as_str),
        Ok("copy-1/versions/20261213T101500Z-my-host-0a1b2c3d.vault")
    );
}
