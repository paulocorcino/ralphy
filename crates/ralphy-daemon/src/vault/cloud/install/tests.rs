use std::path::Path;

use ralphy_cloud_storage::{CloudStorage, InMemory, Key, Meta, Space};
use serde_json::json;

use super::super::super::verbs::{run, run_at, VaultVerb};
use super::super::super::FILE_NAME;
use super::super::{copies, read_states, send};
use super::{install, install_bytes, install_into, Existing, GivenVersion, InstallError};
use crate::registry;

const PASSWORD: &str = "cloud-install-test-password";
const OTHER_PASSWORD: &str = "the-other-project-password";

fn at(text: &str) -> jiff::Timestamp {
    text.parse().expect("a test time")
}

/// A new, open vault with `password` in `checkout`.
fn make_vault(checkout: &Path, store: &Path, password: &str) {
    let payload = json!({ "password": password, "confirm": password });
    let made = run_at(
        VaultVerb::Create,
        checkout,
        store,
        &payload,
        jiff::Timestamp::now(),
    );
    assert_eq!(made["status"], "ok", "{made}");
}

fn connected() -> InMemory {
    let storage = InMemory::new();
    storage.connect().expect("the in-memory adapter connects");
    storage
}

fn vault_bytes(checkout: &Path) -> Vec<u8> {
    std::fs::read(checkout.join(FILE_NAME)).expect("the vault file")
}

fn copy_id(checkout: &Path) -> String {
    let id = super::super::format::vault_id(&vault_bytes(checkout)).expect("a vault header");
    id.expect("a version 2 vault").to_string()
}

/// A folder named `name` under `parent`.
fn folder(parent: &Path, name: &str) -> std::path::PathBuf {
    let path = parent.join(name);
    std::fs::create_dir(&path).expect("a folder");
    path
}

/// One sent vault: its store, its checkout and the one version sent at `when` by `host`.
struct Sent {
    _store: tempfile::TempDir,
    _parent: tempfile::TempDir,
    checkout: std::path::PathBuf,
    copy: String,
}

fn sent(storage: &InMemory, name: &str, host: &str, times: &[&str]) -> Sent {
    let store = tempfile::tempdir().expect("a temp store");
    let parent = tempfile::tempdir().expect("a temp parent");
    let checkout = folder(parent.path(), name);
    make_vault(&checkout, store.path(), PASSWORD);
    for time in times {
        send(storage, &checkout, store.path(), host, at(time)).expect("a send");
    }
    let copy = copy_id(&checkout);
    Sent {
        _store: store,
        _parent: parent,
        checkout,
        copy,
    }
}

fn version_names(storage: &InMemory, copy: &str) -> Vec<String> {
    let space = Space::new("vaults").expect("the vaults space");
    let all = storage
        .list(&space, &format!("{copy}/versions/"))
        .expect("a list");
    all.iter()
        .map(|o| {
            o.key
                .as_str()
                .rsplit('/')
                .next()
                .unwrap_or_default()
                .to_owned()
        })
        .collect()
}

#[test]
fn the_list_shows_copies_of_every_daemon() {
    let storage = connected();
    let a = sent(
        &storage,
        "alpha",
        "Host-A",
        &["2026-12-13T10:00:00Z", "2026-12-13T11:00:00Z"],
    );
    let b = sent(&storage, "beta", "Host-B", &["2026-12-13T09:00:00Z"]);

    let list = copies::list(&storage).expect("a list");
    assert_eq!(list.len(), 2, "{list:?}");
    let of = |copy: &str| {
        list.iter()
            .find(|c| c.copy == copy)
            .unwrap_or_else(|| panic!("no copy {copy} in {list:?}"))
    };
    let alpha = of(&a.copy);
    assert_eq!(alpha.label.folder, "alpha");
    assert_eq!(alpha.origin_host, "Host-A");
    let names: Vec<&str> = alpha.versions.iter().map(|v| v.version.as_str()).collect();
    assert_eq!(names.len(), 2);
    assert!(
        names[0].starts_with("20261213T110000Z-host-a-"),
        "{names:?}"
    );
    assert!(
        names[1].starts_with("20261213T100000Z-host-a-"),
        "{names:?}"
    );
    assert_eq!(alpha.versions[0].host, "host-a");
    assert!(alpha.versions[0].head && !alpha.versions[1].head);
    assert_eq!(
        alpha.versions[0].size,
        u64::try_from(vault_bytes(&a.checkout).len()).expect("a size")
    );
    let beta = of(&b.copy);
    assert_eq!(beta.label.folder, "beta");
    assert_eq!(beta.origin_host, "Host-B");
    assert_eq!(beta.versions.len(), 1);
    assert_eq!(beta.versions[0].host, "host-b");
}

#[test]
fn install_keeps_the_old_vault_as_a_dated_backup() {
    let storage = connected();
    let from = sent(&storage, "from", "Host-A", &["2026-12-13T10:00:00Z"]);
    let version = version_names(&storage, &from.copy).remove(0);
    let store = tempfile::tempdir().expect("a temp store");
    let parent = tempfile::tempdir().expect("a temp parent");
    let target = folder(parent.path(), "target");
    make_vault(&target, store.path(), OTHER_PASSWORD);
    let old = vault_bytes(&target);

    let now = at("2026-12-14T08:09:10Z");
    let installed =
        install(&storage, &target, store.path(), (&from.copy, &version), now).expect("an install");
    let backup = target.join(".ralphy.vault.bak-20261214-080910");
    assert_eq!(installed.backup.as_deref(), Some(backup.as_path()));
    assert_eq!(installed.installed, target.join(FILE_NAME));
    assert_eq!(std::fs::read(&backup).expect("the backup"), old);
    assert_eq!(vault_bytes(&target), vault_bytes(&from.checkout));

    let later = at("2026-12-14T08:09:11Z");
    let again = install(
        &storage,
        &target,
        store.path(),
        (&from.copy, &version),
        later,
    )
    .expect("a second install");
    let second = target.join(".ralphy.vault.bak-20261214-080911");
    assert_eq!(again.backup.as_deref(), Some(second.as_path()));
    assert_eq!(std::fs::read(&backup).expect("the first backup"), old);
}

#[test]
fn install_into_another_project_opens_with_its_own_password() {
    let storage = connected();
    let from = sent(&storage, "from", "Host-A", &["2026-12-13T10:00:00Z"]);
    let version = version_names(&storage, &from.copy).remove(0);
    let store = tempfile::tempdir().expect("a temp store");
    let parent = tempfile::tempdir().expect("a temp parent");
    let target = folder(parent.path(), "another-name");
    make_vault(&target, store.path(), OTHER_PASSWORD);

    install(
        &storage,
        &target,
        store.path(),
        (&from.copy, &version),
        jiff::Timestamp::now(),
    )
    .expect("an install");
    let state = run(VaultVerb::State, &target, store.path(), &json!({}));
    assert_eq!(state["status"], "ok", "{state}");
    assert_eq!(state["state"], "closed", "{state}");
    let keys = super::super::super::keystore::KeyStore::in_store(store.path());
    let kept = keys.identity(&target).expect("the key store reads");
    assert!(kept.is_none(), "the identity of the old vault is forgotten");
    let opened = run(
        VaultVerb::Open,
        &target,
        store.path(),
        &json!({ "password": PASSWORD }),
    );
    assert_eq!(opened["status"], "ok", "{opened}");
}

#[test]
fn an_older_version_can_be_installed() {
    let storage = connected();
    let space = Space::new("vaults").expect("the vaults space");
    let from = sent(
        &storage,
        "from",
        "Host-A",
        &["2026-12-13T10:00:00Z", "2026-12-13T11:00:00Z"],
    );
    let names = version_names(&storage, &from.copy);
    let older = names[0].clone();
    let key = Key::new(&format!("{}/versions/{older}", from.copy)).expect("a key");
    let older_bytes = storage.get(&space, &key).expect("the older bytes");
    let store = tempfile::tempdir().expect("a temp store");
    let parent = tempfile::tempdir().expect("a temp parent");
    let target = folder(parent.path(), "target");

    let installed = install(
        &storage,
        &target,
        store.path(),
        (&from.copy, &older),
        jiff::Timestamp::now(),
    )
    .expect("an install");
    assert_eq!(installed.backup, None);
    assert_eq!(vault_bytes(&target), older_bytes);
    let states = read_states(store.path());
    let space = states.vaults.get(&from.copy).expect("a state of the copy");
    assert_eq!(space.last_version.as_deref(), Some(older.as_str()));
}

#[test]
fn install_refuses_bytes_that_are_not_a_vault() {
    let storage = connected();
    let space = Space::new("vaults").expect("the vaults space");
    let copy = "0b0e8f5e-6c3b-4f6a-9d7e-1a2b3c4d5e6f";
    let name = "20261213T100000Z-host-a-0000abcd.vault";
    let key = Key::new(&format!("{copy}/versions/{name}")).expect("a key");
    storage
        .create(&space, &key, b"not a vault at all", &Meta::default())
        .expect("a create");
    let store = tempfile::tempdir().expect("a temp store");
    let parent = tempfile::tempdir().expect("a temp parent");
    let target = folder(parent.path(), "target");
    make_vault(&target, store.path(), OTHER_PASSWORD);
    let before = vault_bytes(&target);

    let refused = install(
        &storage,
        &target,
        store.path(),
        (copy, name),
        jiff::Timestamp::now(),
    );
    assert!(
        matches!(refused, Err(InstallError::NotAVault)),
        "{refused:?}"
    );
    assert_eq!(vault_bytes(&target), before);
    let files = std::fs::read_dir(&target).expect("the folder").count();
    assert_eq!(files, 1, "no backup or temp file is left");
}

#[test]
fn install_needs_a_registered_checkout() {
    let storage = connected();
    let from = sent(&storage, "from", "Host-A", &["2026-12-13T10:00:00Z"]);
    let version = version_names(&storage, &from.copy).remove(0);
    let store = tempfile::tempdir().expect("a temp store");
    let registry_path = store.path().join("repos.toml");
    registry::save_to(&registry::RegistryStore::default(), &registry_path)
        .expect("an empty registry");

    let refused = install_into(
        &storage,
        (&registry_path, store.path()),
        "not-registered",
        (&from.copy, &version),
        jiff::Timestamp::now(),
    );
    assert!(
        matches!(refused, Err(InstallError::UnknownRepo)),
        "{refused:?}"
    );
}

#[test]
fn an_install_records_the_hash_of_the_installed_vault() {
    use sha2::{Digest, Sha256};
    let storage = connected();
    let from = sent(&storage, "source", "Host-A", &["2026-12-13T10:00:00Z"]);
    let version = version_names(&storage, &from.copy).remove(0);
    let store = tempfile::tempdir().expect("a temp store");
    let parent = tempfile::tempdir().expect("a temp parent");
    let target = folder(parent.path(), "target");

    let now = jiff::Timestamp::now();
    install(&storage, &target, store.path(), (&from.copy, &version), now).expect("an install");
    let installed = vault_bytes(&target);
    let hash = data_encoding::HEXLOWER.encode(&Sha256::digest(&installed));
    let states = read_states(store.path());
    let space = states.vaults.get(&from.copy).expect("a state of the copy");
    assert_eq!(space.sent_hash.as_deref(), Some(hash.as_str()));
}

#[test]
fn an_install_that_expects_no_vault_leaves_a_vault_that_is_there() {
    let storage = connected();
    let from = sent(&storage, "from", "Host-A", &["2026-12-13T10:00:00Z"]);
    let store = tempfile::tempdir().expect("a temp store");
    let parent = tempfile::tempdir().expect("a temp parent");
    let target = folder(parent.path(), "target");
    make_vault(&target, store.path(), OTHER_PASSWORD);
    let before = vault_bytes(&target);
    let version = version_names(&storage, &from.copy).remove(0);
    let given = GivenVersion {
        version: &version,
        created: at("2026-12-13T10:00:00Z"),
        bytes: &vault_bytes(&from.checkout),
    };
    let now = jiff::Timestamp::now();
    let refused = install_bytes(&target, store.path(), &given, Existing::Refuse, now);
    assert!(
        matches!(refused, Err(InstallError::VaultThere)),
        "{refused:?}"
    );
    assert_eq!(vault_bytes(&target), before);
    let files = std::fs::read_dir(&target).expect("the folder").count();
    assert_eq!(files, 1, "no backup or temp file is left");
}
