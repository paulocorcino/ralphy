//! The vault the daemon last wrote (ADR-0092 D2c): a copy kept in the store, a vault file that
//! changed or went away outside the daemon, and the pick of the side to keep. On a temp repo
//! and a temp daemon store.

use std::path::{Path, PathBuf};
use std::process::Command;

use serde_json::{json, Value};

use crate::owner_only::is_owner_only;
use crate::vault::body::Body;
use crate::vault::capture::Capture;
use crate::vault::format;
use crate::vault::keystore::vault_id;
use crate::vault::{run, VaultVerb, FILE_NAME};
use crate::watch::{WatcherManager, MAX_WATCHES};

/// A temp repo with an open vault, and a temp daemon store.
struct Scene {
    repo: tempfile::TempDir,
    store: tempfile::TempDir,
}

impl Scene {
    fn with_vault(password: &str) -> Scene {
        let scene = Scene {
            repo: tempfile::tempdir().expect("a temp repo"),
            store: tempfile::tempdir().expect("a temp store"),
        };
        let out = Command::new("git")
            .arg("-C")
            .arg(scene.path())
            .args(["init", "-q"])
            .output()
            .expect("git is on PATH in the test environment");
        assert!(out.status.success(), "git init: {out:?}");
        let payload = json!({ "repo": "demo", "password": password, "confirm": password });
        assert_ok(&scene.run(VaultVerb::Create, &payload));
        scene
    }

    fn path(&self) -> &Path {
        self.repo.path()
    }

    fn run(&self, verb: VaultVerb, payload: &Value) -> Value {
        run(verb, self.path(), self.store.path(), payload)
    }

    fn state(&self) -> Value {
        self.run(VaultVerb::State, &json!({ "repo": "demo" }))
    }

    fn pick(&self, side: &str) -> Value {
        self.run(VaultVerb::Pick, &json!({ "repo": "demo", "side": side }))
    }

    fn sides(&self) -> Value {
        self.run(VaultVerb::Sides, &json!({ "repo": "demo" }))
    }

    fn write(&self, rel: &str, bytes: &[u8]) {
        let path = self.path().join(rel);
        if let Some(parent) = path.parent() {
            std::fs::create_dir_all(parent).expect("the folder is made");
        }
        std::fs::write(path, bytes).expect("the file is written");
    }

    fn add(&self, rel: &str, bytes: &[u8]) -> Value {
        self.write(rel, bytes);
        self.run(VaultVerb::Add, &json!({ "repo": "demo", "path": rel }))
    }

    /// The bytes of the vault file at the root of the repo.
    fn root(&self) -> Vec<u8> {
        std::fs::read(self.path().join(FILE_NAME)).expect("the vault file reads")
    }

    /// Replaces the vault file as a tool other than the daemon does.
    fn replace_from_outside(&self, bytes: &[u8]) {
        std::fs::write(self.path().join(FILE_NAME), bytes).expect("the vault file is replaced");
    }

    /// The copy of the vault the store keeps: `<store>/vaults/<id>.last.ralphy.vault`.
    fn kept_path(&self) -> PathBuf {
        let canonical = std::fs::canonicalize(self.path()).expect("the repo resolves");
        let id = vault_id(&canonical);
        let name = format!("{id}.last.ralphy.vault");
        self.store.path().join("vaults").join(name)
    }

    fn kept(&self) -> Vec<u8> {
        std::fs::read(self.kept_path()).expect("the kept copy reads")
    }

    fn capture(&self) -> std::sync::Arc<Capture> {
        let watchers = WatcherManager::with_debounce(MAX_WATCHES, DEBOUNCE);
        let registry = self.store.path().join("repos.toml");
        Capture::new(self.store.path(), &registry, watchers, QUIET).expect("the capture starts")
    }
}

const DEBOUNCE: std::time::Duration = std::time::Duration::from_millis(10);
const QUIET: std::time::Duration = std::time::Duration::from_millis(500);

fn assert_ok(reply: &Value) {
    assert_eq!(reply["status"], "ok", "{reply}");
}

fn assert_code(reply: &Value, code: &str) {
    assert_eq!(reply["status"], "error", "{reply}");
    assert_eq!(reply["failure"]["code"], code, "{reply}");
}

/// A vault of the same shape that another password made: the identity of the scene does not
/// open it.
fn another_vault() -> Vec<u8> {
    let created = format::create("correct-horse-vault-d2c-another", &Body::default());
    created.expect("the other vault is made").bytes
}

#[test]
fn each_write_keeps_a_copy_of_the_vault_in_the_store() {
    let scene = Scene::with_vault("correct-horse-vault-d2c-each-write");
    assert_eq!(scene.kept(), scene.root(), "create keeps a copy");
    assert!(is_owner_only(&scene.kept_path()).expect("the protection reads"));
    assert_ok(&scene.add("config/app.env", b"TOKEN=1\n"));
    assert_eq!(scene.kept(), scene.root(), "an add keeps a copy");
    let fields = json!([{ "name": "user", "kind": "text", "value": "ana" }]);
    let save = json!({ "repo": "demo", "secret": "api", "fields": fields });
    assert_ok(&scene.run(VaultVerb::SecretSave, &save));
    assert_eq!(scene.kept(), scene.root(), "a secret save keeps a copy");
}

#[test]
fn a_vault_replaced_from_outside_is_not_written_until_the_operator_picks() {
    let scene = Scene::with_vault("correct-horse-vault-d2c-replaced");
    let older = scene.root();
    assert_ok(&scene.add("config/app.env", b"TOKEN=1\n"));
    scene.replace_from_outside(&older);
    let state = scene.state();
    assert_eq!(state["state"], "changed", "{state}");
    crate::tests::golden::check("vault.state--changed", state, &[]);
    let added = scene.add("config/other.env", b"TOKEN=2\n");
    assert_code(&added, "vault-changed");
    assert_eq!(scene.root(), older, "the file from outside stays");
}

#[test]
fn picking_the_file_on_disk_keeps_it_and_refreshes_the_kept_copy() {
    let scene = Scene::with_vault("correct-horse-vault-d2c-pick-disk");
    let older = scene.root();
    assert_ok(&scene.add("config/app.env", b"TOKEN=1\n"));
    scene.replace_from_outside(&older);
    let picked = scene.pick("disk");
    assert_ok(&picked);
    assert_eq!(picked["picked"], "disk", "{picked}");
    assert_eq!(scene.root(), older, "the file on the disk stays");
    assert_eq!(scene.kept(), older, "the kept copy is the file on the disk");
    assert_eq!(scene.state()["state"], "open");
}

#[test]
fn picking_the_saved_copy_puts_it_back_at_the_root() {
    let scene = Scene::with_vault("correct-horse-vault-d2c-pick-saved");
    assert_ok(&scene.add("config/app.env", b"TOKEN=1\n"));
    let saved = scene.kept();
    let outside = another_vault();
    scene.replace_from_outside(&outside);
    assert_code(&scene.pick("other"), "vault-bad-options");
    assert_eq!(scene.root(), outside, "a refused pick writes nothing");
    let picked = scene.pick("saved");
    assert_ok(&picked);
    assert_eq!(picked["picked"], "saved", "{picked}");
    assert_eq!(scene.root(), saved, "the kept copy is back at the root");
    assert_eq!(scene.state()["state"], "open");
}

#[test]
fn a_deleted_vault_is_restored_from_the_kept_copy() {
    let scene = Scene::with_vault("correct-horse-vault-d2c-deleted");
    assert_ok(&scene.add("config/app.env", b"TOKEN=1\n"));
    let saved = scene.root();
    std::fs::remove_file(scene.path().join(FILE_NAME)).expect("the vault file goes");
    let state = scene.state();
    assert_eq!(state["state"], "gone", "{state}");
    crate::tests::golden::check("vault.state--gone", state, &[]);
    assert_ok(&scene.pick("saved"));
    assert_eq!(scene.root(), saved, "the kept copy is back at the root");
    assert_eq!(scene.state()["state"], "open");
}

#[test]
fn creating_over_a_deleted_vault_is_refused_and_keeps_the_kept_copy() {
    let scene = Scene::with_vault("correct-horse-vault-d2c-create-gone");
    let saved = scene.kept();
    std::fs::remove_file(scene.path().join(FILE_NAME)).expect("the vault file goes");
    let password = "correct-horse-vault-d2c-create-again";
    let payload = json!({ "repo": "demo", "password": password, "confirm": password });
    assert_code(&scene.run(VaultVerb::Create, &payload), "vault-changed");
    assert_eq!(scene.kept(), saved, "the kept copy is the only copy left");
    assert!(!scene.path().join(FILE_NAME).exists());
}

#[test]
fn picking_the_disk_side_of_a_deleted_vault_forgets_it() {
    let scene = Scene::with_vault("correct-horse-vault-d2c-forget");
    std::fs::remove_file(scene.path().join(FILE_NAME)).expect("the vault file goes");
    assert_eq!(scene.state()["state"], "gone");
    assert_ok(&scene.pick("disk"));
    assert!(!scene.kept_path().exists(), "the kept copy is gone");
    let state = scene.state();
    assert_eq!(state["state"], "none", "{state}");
}

#[tokio::test(flavor = "multi_thread")]
async fn a_capture_after_an_outside_change_does_not_overwrite_the_file() {
    let scene = Scene::with_vault("correct-horse-vault-d2c-capture");
    assert_ok(&scene.add("config/app.env", b"TOKEN=1\n"));
    let older = scene.root();
    assert_ok(&scene.add("config/other.env", b"TOKEN=2\n"));
    scene.replace_from_outside(&older);
    scene.write("config/app.env", b"TOKEN=changed\n");
    scene.capture().catch_up();
    assert_eq!(scene.root(), older, "the capture wrote nothing");
}

#[test]
fn the_sides_of_a_changed_vault_show_counts_only_when_the_file_opens() {
    let scene = Scene::with_vault("correct-horse-vault-d2c-sides");
    let older = scene.root();
    assert_ok(&scene.add("config/app.env", b"TOKEN=1\n"));
    scene.replace_from_outside(&older);
    let sides = scene.sides();
    let disk = &sides["sides"][0];
    let saved = &sides["sides"][1];
    assert_eq!(
        (&disk["side"], &saved["side"]),
        (&json!("disk"), &json!("saved"))
    );
    assert!(
        disk["modified"].is_string() && saved["modified"].is_string(),
        "{sides}"
    );
    assert_eq!((&disk["entries"], &disk["secrets"]), (&json!(0), &json!(0)));
    assert_eq!(
        (&saved["entries"], &saved["secrets"]),
        (&json!(1), &json!(0))
    );
    let volatile = ["/sides/0/modified", "/sides/1/modified"];
    crate::tests::golden::check("vault.sides--changed", sides, &volatile);

    scene.replace_from_outside(&another_vault());
    let sides = scene.sides();
    let disk = &sides["sides"][0];
    assert!(disk["modified"].is_string(), "{sides}");
    assert_eq!(disk["opens"], false, "{sides}");
    assert!(
        disk.get("entries").is_none() && disk.get("secrets").is_none(),
        "{sides}"
    );
    assert_eq!(sides["sides"][1]["entries"], 1, "{sides}");
}

#[test]
fn a_vault_from_before_the_kept_copy_is_adopted_without_a_question() {
    let scene = Scene::with_vault("correct-horse-vault-d2c-adopted");
    std::fs::remove_file(scene.kept_path()).expect("the kept copy goes");
    assert_eq!(scene.state()["state"], "open");
    assert_eq!(scene.kept(), scene.root(), "the vault is adopted");
    assert_ok(&scene.add("config/app.env", b"TOKEN=1\n"));
}
