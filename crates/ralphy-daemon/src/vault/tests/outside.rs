//! Files outside the checkout on a temp checkout, a temp folder outside it and a temp daemon
//! store: the absolute entry, its watch across a restart, its restore, and this host's list.

use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::time::Duration;

use serde_json::{json, Value};

use super::capture::link_file;
use crate::dispatch::Verb;
use crate::owner_only::is_owner_only;
use crate::vault::body::{Anchor, Body, Entry};
use crate::vault::capture::Capture;
use crate::vault::entries::{self, Snapshot};
use crate::vault::format;
use crate::vault::keystore::KeyStore;
use crate::vault::outside::watch_name;
use crate::vault::{refusal, run, VaultCaller, VaultVerb, FILE_NAME};
use crate::watch::{WatcherManager, MAX_WATCHES};
use crate::DaemonFailure;

const DEBOUNCE: Duration = Duration::from_millis(10);
const QUIET: Duration = Duration::from_millis(500);
const TIME: &str = "2026-12-10T12:00:00Z";

/// A temp checkout, a temp folder outside it, and a temp daemon store.
struct Scene {
    checkout: tempfile::TempDir,
    outside: tempfile::TempDir,
    store: tempfile::TempDir,
}

impl Scene {
    fn new() -> Scene {
        Scene {
            checkout: tempfile::tempdir().expect("a temp checkout"),
            outside: tempfile::tempdir().expect("a temp folder outside the checkout"),
            store: tempfile::tempdir().expect("a temp store"),
        }
    }

    /// A checkout with an open vault made by `vault.create`.
    fn with_vault(password: &str) -> Scene {
        let scene = Scene::new();
        let payload = json!({ "repo": "demo", "password": password, "confirm": password });
        assert_ok(&scene.run(VaultVerb::Create, &payload));
        scene
    }

    fn run(&self, verb: VaultVerb, payload: &Value) -> Value {
        run(verb, self.checkout.path(), self.store.path(), payload)
    }

    /// The absolute path of `name` in the folder outside the checkout.
    fn file(&self, name: &str) -> PathBuf {
        self.outside.path().join(name)
    }

    fn write(&self, name: &str, bytes: &[u8]) -> PathBuf {
        let path = self.file(name);
        std::fs::write(&path, bytes).expect("the outside file is written");
        path
    }

    fn add(&self, file: &Path) -> Value {
        let path = file.to_str().expect("a temp path is text");
        self.run(VaultVerb::Add, &json!({ "repo": "demo", "path": path }))
    }

    fn keys(&self) -> KeyStore {
        KeyStore::in_store(self.store.path())
    }

    fn body(&self) -> Body {
        let bytes = std::fs::read(self.checkout.path().join(FILE_NAME)).expect("the vault reads");
        let identity = self
            .keys()
            .identity(self.checkout.path())
            .expect("the store reads");
        format::read_body(&bytes, &identity.expect("the vault is open")).expect("the body reads")
    }

    /// The one entry of the vault.
    fn entry(&self) -> Entry {
        let body = self.body();
        let only = body.entries.first().expect("the vault keeps one entry");
        assert_eq!(body.entries.len(), 1, "{:?}", body.entries);
        only.clone()
    }

    /// The contents of the versions of the one entry, oldest first.
    fn versions(&self) -> Vec<Vec<u8>> {
        let entry = self.entry();
        entry.versions.iter().map(|v| v.content.clone()).collect()
    }

    fn capture(&self) -> Arc<Capture> {
        let watchers = WatcherManager::with_debounce(MAX_WATCHES, DEBOUNCE);
        let registry = self.store.path().join("repos.toml");
        Capture::new(self.store.path(), &registry, watchers, QUIET).expect("the capture starts")
    }
}

fn assert_ok(reply: &Value) {
    assert_eq!(reply["status"], "ok", "{reply}");
}

fn assert_failure(reply: &Value, code: &str) {
    assert_eq!(reply["status"], "error", "{reply}");
    assert_eq!(reply["failure"]["code"], code, "{reply}");
}

fn canonical(path: &Path) -> PathBuf {
    std::fs::canonicalize(path).expect("the path resolves")
}

/// Polls `done` for up to ten seconds.
async fn wait_for(done: impl Fn() -> bool) {
    for _ in 0..200 {
        if done() {
            return;
        }
        tokio::time::sleep(Duration::from_millis(50)).await;
    }
}

#[test]
fn an_outside_file_is_added_with_its_absolute_path() {
    let scene = Scene::with_vault("correct-horse-vault-v6-add-outside");
    let file = scene.write(".npmrc", b"//registry/:_authToken=v6-add\n");
    assert_ok(&scene.add(&file));
    let entry = scene.entry();
    assert_eq!(entry.anchor, Anchor::Absolute);
    let path = Path::new(&entry.path);
    assert!(path.is_absolute(), "{}", entry.path);
    assert_eq!(canonical(path), canonical(&file));
    assert_eq!(
        scene.versions(),
        [b"//registry/:_authToken=v6-add\n".to_vec()]
    );
}

#[tokio::test(flavor = "multi_thread")]
async fn a_change_to_an_outside_file_gives_a_version() {
    let scene = Scene::with_vault("correct-horse-vault-v6-change-outside");
    let file = scene.write("credentials", b"v0");
    assert_ok(&scene.add(&file));
    let capture = scene.capture();
    capture.follow(scene.checkout.path());
    std::fs::write(&file, b"v1").expect("the file changes");
    wait_for(|| scene.versions().len() > 1).await;
    assert_eq!(scene.versions(), [b"v0".to_vec(), b"v1".to_vec()]);
}

#[tokio::test(flavor = "multi_thread")]
async fn the_watch_on_an_outside_file_survives_a_daemon_restart() {
    let scene = Scene::with_vault("correct-horse-vault-v6-restart-outside");
    let file = scene.write("credentials", b"before");
    assert_ok(&scene.add(&file));
    let first = scene.capture();
    first.catch_up();
    drop(first);

    let second = scene.capture();
    second.catch_up();
    std::fs::write(&file, b"after the restart").expect("the file changes");
    wait_for(|| scene.versions().len() > 1).await;
    let kept = scene.versions();
    assert_eq!(kept, [b"before".to_vec(), b"after the restart".to_vec()]);
}

#[tokio::test(flavor = "multi_thread")]
async fn the_watch_on_a_missing_folder_starts_when_the_folder_appears() {
    let scene = Scene::with_vault("correct-horse-vault-v6-missing-folder");
    let folder = scene.file("app");
    std::fs::create_dir(&folder).expect("the folder");
    let file = folder.join("credentials");
    std::fs::write(&file, b"v0").expect("the file");
    assert_ok(&scene.add(&file));
    std::fs::remove_dir_all(&folder).expect("the folder goes");
    let capture = scene.capture();
    capture.follow(scene.checkout.path());

    std::fs::create_dir(&folder).expect("the folder is back");
    std::fs::write(&file, b"v1").expect("the file is back");
    wait_for(|| scene.versions().len() > 1).await;
    assert_eq!(scene.versions(), [b"v0".to_vec(), b"v1".to_vec()]);

    let kept = PathBuf::from(scene.entry().path);
    let watched = kept.parent().expect("the file has a folder");
    let name = watch_name(&canonical(scene.checkout.path()), watched);
    wait_for(|| capture.watchers.watch_refcount(&name, "") == 1).await;
    std::fs::write(&file, b"v2").expect("the file changes");
    wait_for(|| scene.versions().len() > 2).await;
    assert_eq!(scene.versions().last(), Some(&b"v2".to_vec()));
}

#[test]
fn an_outside_entry_restores_to_its_path_owner_only() {
    let scene = Scene::with_vault("correct-horse-vault-v6-restore-outside");
    let file = scene.write("token.txt", b"TOKEN=v6-restore\n");
    assert_ok(&scene.add(&file));
    std::fs::remove_file(&file).expect("the file goes");
    let path = scene.entry().path;
    let payload = json!({ "repo": "demo", "path": path, "confirm": true });
    let reply = scene.run(VaultVerb::Restore, &payload);
    assert_eq!(reply["restored"], true, "{reply}");
    assert_eq!(
        std::fs::read(&file).expect("the file is back"),
        b"TOKEN=v6-restore\n"
    );
    assert!(is_owner_only(&file).expect("the protection reads"));
}

#[test]
fn adding_an_outside_file_is_refused_to_a_bearer_caller() {
    let scene = Scene::new();
    let file = scene.write("id_ed25519", b"a key");
    let payload = json!({ "repo": "demo", "path": file.to_str().expect("a text path") });
    let verb = VaultVerb::of_command(Verb::VaultAdd, &payload).expect("a vault verb");
    assert_eq!(verb, VaultVerb::AddOutside);
    assert_eq!(
        refusal(verb, VaultCaller::Bearer, true),
        Some(DaemonFailure::VaultOperatorOnly)
    );
    assert_eq!(refusal(verb, VaultCaller::Operator, true), None);
}

/// A vault in `scene`'s checkout whose body names `path` as an absolute entry with the content
/// `old`, as a vault committed on another host holds it; this host's list does not name it.
fn vault_of_another_host(scene: &Scene, path: &str, old: &[u8]) {
    let mut body = Body::default();
    let file = Snapshot {
        content: old,
        executable: false,
        time: TIME,
    };
    entries::add(&mut body, path, file).expect("it fits");
    for entry in &mut body.entries {
        entry.anchor = Anchor::Absolute;
    }
    let created = format::create("correct-horse-vault-v6-other-host", &body).expect("create");
    let checkout = scene.checkout.path();
    std::fs::write(checkout.join(FILE_NAME), created.bytes).expect("the vault is written");
    scene
        .keys()
        .keep(checkout, &created.identity)
        .expect("the vault is open");
}

#[test]
fn an_outside_entry_of_another_host_is_not_read_or_restored_to_its_path() {
    let runtime = tokio::runtime::Runtime::new().expect("a runtime");
    let _entered = runtime.enter();
    let scene = Scene::new();
    let file = scene.write("id_rsa", b"a key of this host");
    let path = file.to_str().expect("a text path").to_owned();
    vault_of_another_host(&scene, &path, b"old");

    scene.capture().follow(scene.checkout.path());
    assert_eq!(scene.versions(), [b"old".to_vec()]);

    let payload = json!({ "repo": "demo", "path": path, "confirm": true, "overwrite": true });
    assert_failure(&scene.run(VaultVerb::Restore, &payload), "vault-bad-target");
    assert_eq!(
        std::fs::read(&file).expect("it reads"),
        b"a key of this host"
    );

    let inside = json!({
        "repo": "demo", "path": path, "target": "restored/id_rsa", "confirm": true,
    });
    assert_eq!(scene.run(VaultVerb::Restore, &inside)["restored"], true);
    let restored = scene.checkout.path().join("restored").join("id_rsa");
    assert_eq!(std::fs::read(restored).expect("it reads"), b"old");
}

#[test]
fn an_outside_path_in_a_git_folder_or_to_a_vault_file_is_refused() {
    let scene = Scene::with_vault("correct-horse-vault-v6-outside-bad-path");
    let git = scene.file(".git");
    std::fs::create_dir(&git).expect("a .git folder");
    std::fs::write(git.join("config"), b"[core]").expect("a git file");
    let vault = scene.write(FILE_NAME, b"another vault");
    for bad in [git.join("config"), vault] {
        assert_failure(&scene.add(&bad), "vault-bad-path");
    }
    assert_eq!(scene.body().entries, []);
}

/// `scene` with the outside file `name` added as `old`, then swapped for a link to another
/// file of this host; `None` when this computer refuses a link.
fn swapped_for_a_link(scene: &Scene, name: &str, old: &[u8]) -> Option<PathBuf> {
    let file = scene.write(name, old);
    assert_ok(&scene.add(&file));
    let secret = scene.write("id_ed25519", b"a key of this host");
    std::fs::remove_file(&file).expect("the file goes");
    link_file(&secret, &file).then_some(file)
}

#[test]
fn an_outside_file_swapped_for_a_link_gives_no_version() {
    let runtime = tokio::runtime::Runtime::new().expect("a runtime");
    let _entered = runtime.enter();
    let scene = Scene::with_vault("correct-horse-vault-v6-outside-link");
    if swapped_for_a_link(&scene, "credentials", b"old").is_none() {
        return;
    }
    scene.capture().follow(scene.checkout.path());
    assert_eq!(scene.versions(), [b"old".to_vec()]);
}

#[test]
fn an_outside_file_swapped_for_a_link_is_not_restored_through_it() {
    let scene = Scene::with_vault("correct-horse-vault-v6-restore-link");
    let Some(file) = swapped_for_a_link(&scene, "token.txt", b"old") else {
        return;
    };
    let path = scene.entry().path;
    let payload = json!({ "repo": "demo", "path": path, "confirm": true, "overwrite": true });
    assert_failure(&scene.run(VaultVerb::Restore, &payload), "vault-bad-target");
    assert_eq!(
        std::fs::read(scene.file("id_ed25519")).expect("it reads"),
        b"a key of this host"
    );
    assert!(file.exists());
}

/// Makes `link` point to the folder `target`, or `false` when this computer refuses it.
fn link_folder(target: &Path, link: &Path) -> bool {
    #[cfg(unix)]
    let made = std::os::unix::fs::symlink(target, link);
    #[cfg(windows)]
    let made = std::os::windows::fs::symlink_dir(target, link);
    match made {
        Ok(()) => true,
        Err(e) => {
            eprintln!("skipped: no symbolic link here: {e}");
            false
        }
    }
}

#[test]
fn a_restore_makes_no_folder_through_a_folder_swapped_for_a_link() {
    let scene = Scene::with_vault("correct-horse-vault-v6-restore-folder-link");
    let deep = scene.file("a").join("b");
    std::fs::create_dir_all(&deep).expect("the folders");
    std::fs::write(deep.join("token.txt"), b"old").expect("the file");
    assert_ok(&scene.add(&deep.join("token.txt")));
    let elsewhere = tempfile::tempdir().expect("another folder of this host");
    std::fs::remove_dir_all(scene.file("a")).expect("the folders go");
    if !link_folder(elsewhere.path(), &scene.file("a")) {
        return;
    }
    let path = scene.entry().path;
    let payload = json!({ "repo": "demo", "path": path, "confirm": true });
    assert_failure(&scene.run(VaultVerb::Restore, &payload), "vault-bad-target");
    assert!(!elsewhere.path().join("b").exists(), "a folder was made");
}
