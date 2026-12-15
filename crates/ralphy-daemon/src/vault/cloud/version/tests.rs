//! The core send over given bytes: one version under the given host and parent, the rotation,
//! and no record in the daemon store.

use ralphy_cloud_storage::{CloudStorage, InMemory, Object, Space};
use serde_json::json;

use super::super::super::format::{self, VaultId};
use super::super::super::FILE_NAME;
use super::super::history::KEPT_VERSIONS;
use super::{send_bytes, Label};

const PASSWORD: &str = "send-bytes-test-password";

/// A temp daemon store, the bytes of a new vault made in it, and its vault id.
fn vault_bytes() -> (tempfile::TempDir, Vec<u8>, VaultId) {
    let store = tempfile::tempdir().expect("a temp store");
    let checkout = tempfile::tempdir().expect("a temp checkout");
    let payload = json!({ "password": PASSWORD, "confirm": PASSWORD });
    let made = crate::vault::run(
        crate::vault::VaultVerb::Create,
        checkout.path(),
        store.path(),
        &payload,
    );
    assert_eq!(made["status"], "ok", "{made}");
    let bytes = std::fs::read(checkout.path().join(FILE_NAME)).expect("the vault file");
    let id = format::vault_id(&bytes)
        .expect("a vault header")
        .expect("a version 2 vault");
    (store, bytes, id)
}

fn connected() -> InMemory {
    let storage = InMemory::new();
    storage.connect().expect("the in-memory adapter connects");
    storage
}

fn list(storage: &InMemory, prefix: &str) -> Vec<Object> {
    let space = Space::new("vaults").expect("the vaults space");
    storage.list(&space, prefix).expect("a list")
}

fn at(minute: i64) -> jiff::Timestamp {
    let start: jiff::Timestamp = "2026-12-14T08:00:00Z".parse().expect("a test time");
    start + jiff::SignedDuration::from_mins(minute)
}

fn label(host: &str, now: jiff::Timestamp) -> Label {
    Label::new("project".to_owned(), None, host, now)
}

#[test]
fn a_send_of_given_bytes_writes_one_version_with_the_given_host_and_parent() {
    let (_store, bytes, id) = vault_bytes();
    let storage = connected();
    let name =
        send_bytes(&storage, id, &bytes, &label("vps", at(0)), Some("p.vault")).expect("a send");

    assert!(name.contains("-vps-"), "{name}");
    let versions = list(&storage, &format!("{id}/versions/"));
    assert_eq!(versions.len(), 1);
    assert!(versions[0].key.as_str().ends_with(&name), "{name}");
    assert_eq!(versions[0].meta.get("host"), Some("vps"));
    assert_eq!(versions[0].meta.get("parent"), Some("p.vault"));
    assert_eq!(list(&storage, &format!("{id}/meta.json")).len(), 1);
}

#[test]
fn a_send_of_given_bytes_records_nothing_in_the_store() {
    let (store, bytes, id) = vault_bytes();
    let storage = connected();
    send_bytes(&storage, id, &bytes, &label("vps", at(0)), None).expect("a send");

    assert!(!store.path().join("cloud-vaults.json").exists());
    let registry = store.path().join("repos.toml");
    let noted = crate::vault::send_problems(store.path(), &registry);
    assert!(
        noted.iter().all(|p| p.vault_id != id.to_string()),
        "{noted:?}"
    );
}

#[test]
fn a_send_of_given_bytes_keeps_the_newest_versions() {
    let (_store, bytes, id) = vault_bytes();
    let storage = connected();
    let mut parent: Option<String> = None;
    for minute in 0..7 {
        let sent = send_bytes(
            &storage,
            id,
            &bytes,
            &label("vps", at(minute)),
            parent.as_deref(),
        );
        parent = Some(sent.expect("a send"));
    }
    assert_eq!(
        list(&storage, &format!("{id}/versions/")).len(),
        KEPT_VERSIONS
    );
}
