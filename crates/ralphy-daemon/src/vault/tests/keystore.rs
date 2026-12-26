//! The key store and the create and open verbs, on a temp checkout and a temp daemon store.

use std::path::Path;

use serde_json::{json, Value};

use crate::vault::body::Body;
use crate::vault::format::{self, HEADER_V2};
use crate::vault::keystore::KeyStore;
use crate::vault::{run, VaultVerb, FILE_NAME};

/// A temp checkout and a temp daemon store.
struct Scene {
    checkout: tempfile::TempDir,
    store: tempfile::TempDir,
}

impl Scene {
    fn new() -> Scene {
        Scene {
            checkout: tempfile::tempdir().expect("a temp checkout"),
            store: tempfile::tempdir().expect("a temp store"),
        }
    }

    fn run(&self, verb: VaultVerb, payload: &Value) -> Value {
        run(verb, self.checkout.path(), self.store.path(), payload)
    }

    /// Makes the checkout a git repo, so `vault.state` says whether git tracks the vault.
    fn git_init(&self) {
        let out = std::process::Command::new("git")
            .arg("-C")
            .arg(self.checkout.path())
            .args(["init", "-q"])
            .output()
            .expect("git is on PATH in the test environment");
        assert!(out.status.success(), "git init: {out:?}");
    }

    /// A vault made by the format alone, so the key store does not know it yet.
    fn vault_locked_with(&self, password: &str) {
        let created = format::create(password, &Body::default()).expect("the vault is made");
        std::fs::write(self.checkout.path().join(FILE_NAME), created.bytes)
            .expect("the vault is written");
    }
}

fn create(password: &str) -> Value {
    json!({ "repo": "demo", "password": password, "confirm": password })
}

fn open(password: &str) -> Value {
    json!({ "repo": "demo", "password": password })
}

fn assert_ok(reply: &Value) {
    assert_eq!(reply["status"], "ok", "{reply}");
}

/// The reply is the catalog failure `code`, whose cause the ADE shows.
fn assert_failure(reply: &Value, code: &str, cause: &str) {
    assert_eq!(reply["status"], "error", "{reply}");
    assert_eq!(reply["failure"]["domain"], "daemon", "{reply}");
    assert_eq!(reply["failure"]["code"], code, "{reply}");
    assert_eq!(reply["failure"]["text"]["cause"], cause, "{reply}");
}

/// The reply equals the shared reply file the UI tests read (`ui-tests/fixtures/`).
fn assert_shared(reply: &Value, fixture: &str) {
    let shared: Value = serde_json::from_str(fixture).expect("the fixture is JSON");
    assert_eq!(reply, &shared, "the reply differs from its shared fixture");
}

/// Every file under `dir`, with its bytes.
fn files_under(dir: &Path) -> Vec<(std::path::PathBuf, Vec<u8>)> {
    let mut found = Vec::new();
    let mut todo = vec![dir.to_path_buf()];
    while let Some(next) = todo.pop() {
        for entry in std::fs::read_dir(&next).expect("the folder reads") {
            let path = entry.expect("the entry reads").path();
            if path.is_dir() {
                todo.push(path);
            } else {
                let bytes = std::fs::read(&path).expect("the file reads");
                found.push((path, bytes));
            }
        }
    }
    found
}

#[test]
fn create_writes_a_binary_vault_at_the_checkout_root() {
    let scene = Scene::new();
    let reply = scene.run(VaultVerb::Create, &create("correct-horse-vault-c21-create"));
    assert_shared(
        &reply,
        include_str!("../../../ui-tests/fixtures/vault.create.json"),
    );
    let bytes = std::fs::read(scene.checkout.path().join(".ralphy.vault")).expect("the vault");
    assert!(
        bytes.starts_with(HEADER_V2),
        "the file starts with the header"
    );
    assert!(HEADER_V2.starts_with(b"RALPHY-VAULT 2"));
}

#[test]
fn a_password_under_15_characters_is_refused_by_the_verb() {
    let scene = Scene::new();
    let reply = scene.run(VaultVerb::Create, &create("fourteen-chars"));
    assert_failure(
        &reply,
        "vault-password-too-short",
        "the password needs at least 15 characters",
    );
    assert!(!scene.checkout.path().join(FILE_NAME).exists());
    assert!(
        files_under(scene.store.path()).is_empty(),
        "nothing is kept"
    );
}

#[test]
fn open_stores_the_identity_owner_only() {
    let scene = Scene::new();
    let password = "correct-horse-vault-c23-open";
    scene.vault_locked_with(password);
    let keys = KeyStore::in_store(scene.store.path());
    let identity = keys
        .identity_path(scene.checkout.path())
        .expect("the identity path");
    assert!(!identity.exists(), "a vault made elsewhere is not open yet");

    assert_ok(&scene.run(VaultVerb::Open, &open(password)));
    assert!(identity.exists(), "the identity is kept");
    assert_eq!(
        identity.parent(),
        Some(scene.store.path().join("vaults").as_path())
    );
    assert!(crate::owner_only::is_owner_only(&identity).expect("the protection reads"));
}

#[test]
fn the_password_is_never_stored() {
    let scene = Scene::new();
    let password = "correct-horse-vault-c24-never-stored";
    assert_ok(&scene.run(VaultVerb::Create, &create(password)));
    assert_ok(&scene.run(VaultVerb::Open, &open(password)));
    let mut files = files_under(scene.store.path());
    files.extend(files_under(scene.checkout.path()));
    let kept = files
        .iter()
        .filter(|(p, _)| p.to_string_lossy().ends_with(".last.ralphy.vault"));
    assert_eq!(kept.count(), 1, "the store keeps a copy of the vault");
    assert!(
        files.len() >= 4,
        "the vault, its copy, the identity and its record"
    );
    for (path, bytes) in files {
        assert!(
            !bytes
                .windows(password.len())
                .any(|w| w == password.as_bytes()),
            "{} holds the password",
            path.display()
        );
    }
}

#[test]
fn an_open_vault_stays_open_after_a_daemon_restart() {
    let scene = Scene::new();
    scene.git_init();
    let password = "correct-horse-vault-c25-restart";
    scene.vault_locked_with(password);
    assert_eq!(scene.run(VaultVerb::State, &json!({}))["state"], "closed");
    let opened = scene.run(VaultVerb::Open, &open(password));
    assert_shared(
        &opened,
        include_str!("../../../ui-tests/fixtures/vault.open.json"),
    );

    // A daemon that starts again has only its store on disk.
    let restarted = KeyStore::in_store(scene.store.path());
    assert!(restarted
        .identity(scene.checkout.path())
        .expect("the store reads")
        .is_some());
    let reply = scene.run(VaultVerb::State, &json!({}));
    assert_shared(
        &reply,
        include_str!("../../../ui-tests/fixtures/vault.state.json"),
    );
}

#[test]
fn a_wrong_password_fails_with_a_clear_message() {
    let scene = Scene::new();
    scene.vault_locked_with("correct-horse-vault-c26-right");
    let reply = scene.run(VaultVerb::Open, &open("correct-horse-vault-c26-wrong"));
    assert_failure(
        &reply,
        "vault-wrong-password",
        "the password does not open this vault",
    );
    let shared = include_str!("../../../ui-tests/fixtures/vault.open--wrong-password.json");
    assert_shared(&reply, shared);
    assert_eq!(scene.run(VaultVerb::State, &json!({}))["state"], "closed");
}

#[test]
fn a_checkout_with_no_vault_states_none() {
    let scene = Scene::new();
    scene.git_init();
    let none = scene.run(VaultVerb::State, &json!({}));
    assert_shared(
        &none,
        include_str!("../../../ui-tests/fixtures/vault.state--none.json"),
    );
}

/// A store with a store key and the open vault of `scene` in it.
fn sealed_vault(password: &str) -> (Scene, KeyStore) {
    let scene = Scene::new();
    crate::sealed::ensure_store_key(scene.store.path()).expect("a store key");
    assert_ok(&scene.run(VaultVerb::Create, &create(password)));
    let keys = KeyStore::in_store(scene.store.path());
    (scene, keys)
}

#[test]
fn an_identity_set_aside_still_opens() {
    let (scene, keys) = sealed_vault("correct-horse-vault-s2-set-aside");
    let checkout = scene.checkout.path();
    let path = keys.identity_path(checkout).expect("the identity path");
    let file = std::fs::read(&path).expect("the identity file");
    assert!(file.starts_with(b"RALPHY-SEALED 1\n"));

    keys.set_aside(checkout).expect("set aside");
    assert!(keys.identity(checkout).expect("closed").is_none());
    let old = keys.old_identity(checkout).expect("it opens");
    let vault = std::fs::read(checkout.join(FILE_NAME)).expect("the vault");
    format::read_body(&vault, &old.expect("an old identity")).expect("the same identity");

    keys.take_back(checkout).expect("taken back");
    assert!(keys.identity(checkout).expect("it opens").is_some());
}

/// A move of the store key holds the lock from its first read of an identity to its last write.
#[test]
fn a_change_of_a_kept_identity_waits_for_the_store_lock() {
    type Change = fn(&KeyStore, &Path) -> anyhow::Result<()>;
    let (scene, keys) = sealed_vault("correct-horse-vault-s2-store-lock");
    let checkout = scene.checkout.path();
    let changes: [(&str, Change); 5] = [
        ("set aside", KeyStore::set_aside),
        ("taken back", KeyStore::take_back),
        ("set aside again", KeyStore::set_aside),
        ("the old one is deleted", KeyStore::forget_old),
        ("both are deleted", KeyStore::forget),
    ];
    for (name, change) in changes {
        let lock = crate::sealed::StoreLock::take(scene.store.path()).expect("the lock");
        std::thread::scope(|threads| {
            let done = threads.spawn(|| change(&keys, checkout));
            std::thread::sleep(std::time::Duration::from_millis(200));
            assert!(!done.is_finished(), "{name}: it did not wait");
            drop(lock);
            done.join().expect("no panic").expect(name);
        });
    }
}

#[test]
fn a_vault_whose_identity_fails_is_closed() {
    let password = "correct-horse-vault-s2-identity-fails";
    let (scene, keys) = sealed_vault(password);
    let checkout = scene.checkout.path();
    assert_eq!(keys.open_vaults().expect("the store reads").len(), 1);
    let path = keys.identity_path(checkout).expect("the identity path");
    let mut file = std::fs::read(&path).expect("the identity file");
    *file.last_mut().expect("a byte") ^= 1;
    std::fs::write(&path, &file).expect("a changed byte");

    assert_eq!(scene.run(VaultVerb::State, &json!({}))["state"], "closed");
    assert_eq!(keys.open_vaults().expect("the store reads"), []);
    let read = crate::vault::capture::read_open(checkout, &keys);
    assert!(matches!(
        read,
        Err(crate::vault::capture::BodyError::Closed)
    ));
    let named = "the identity of an open vault cannot be used: ";
    let error = keys.identity(checkout).err().expect("not absent");
    assert!(error.to_string().starts_with(named), "{error}");
    assert_eq!(std::fs::read(&path).expect("the file"), file);

    assert_ok(&scene.run(VaultVerb::Open, &open(password)));
    assert_eq!(scene.run(VaultVerb::State, &json!({}))["state"], "open");
}
