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
fn attributes_appends_the_binary_line_once() {
    let scene = Scene::new();
    scene.git_init();
    let path = scene.checkout.path().join(".gitattributes");
    std::fs::write(&path, "*.png binary").expect("the attributes are written");
    let none = scene.run(VaultVerb::State, &json!({}));
    assert_shared(
        &none,
        include_str!("../../../ui-tests/fixtures/vault.state--none.json"),
    );
    let added = scene.run(VaultVerb::Attributes, &json!({}));
    assert_shared(
        &added,
        include_str!("../../../ui-tests/fixtures/vault.attributes.json"),
    );
    assert_ok(&scene.run(VaultVerb::Attributes, &json!({})));
    let text = std::fs::read_to_string(&path).expect("the attributes read");
    assert_eq!(text, "*.png binary\n.ralphy.vault binary\n");
    assert_eq!(
        scene.run(VaultVerb::State, &json!({}))["gitattributes"],
        true
    );
}
