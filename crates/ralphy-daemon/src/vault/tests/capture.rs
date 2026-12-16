//! Capture and the entry verbs on a temp checkout and a temp daemon store: the watcher with a
//! short debounce, the quiet time, the scan at start, the git warnings and the full vault.

use std::io::Read;
use std::path::Path;
use std::process::Command;
use std::sync::{Arc, Mutex};
use std::time::{Duration, SystemTime};

use serde_json::{json, Value};

use crate::attention::{self, Kind, RunsRead};
use crate::vault::body::Body;
use crate::vault::capture::{read_capped, replace, Capture};
use crate::vault::entries::{self, Snapshot, ENTRY_LIMIT};
use crate::vault::format;
use crate::vault::keystore::{self, KeyStore};
use crate::vault::{full_vaults, run, VaultVerb, FILE_NAME};
use crate::watch::{WatcherManager, MAX_WATCHES};

/// The debounce of the watcher in these tests: shorter than the gap between two writes.
const DEBOUNCE: Duration = Duration::from_millis(10);
const QUIET: Duration = Duration::from_millis(500);
/// Longer than the debounce and the quiet time together, with room for a slow runner.
const SETTLE: Duration = Duration::from_millis(1500);
const TIME: &str = "2026-12-10T12:00:00Z";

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

    /// A checkout with an open vault made by `vault.create`.
    fn with_vault(password: &str) -> Scene {
        let scene = Scene::new();
        scene.create(password);
        scene
    }

    fn create(&self, password: &str) {
        let payload = json!({ "repo": "demo", "password": password, "confirm": password });
        assert_ok(&self.run(VaultVerb::Create, &payload));
    }

    fn path(&self) -> &Path {
        self.checkout.path()
    }

    fn run(&self, verb: VaultVerb, payload: &Value) -> Value {
        run(verb, self.path(), self.store.path(), payload)
    }

    fn add(&self, rel: &str) -> Value {
        self.run(VaultVerb::Add, &json!({ "repo": "demo", "path": rel }))
    }

    fn write(&self, rel: &str, bytes: &[u8]) {
        let path = self.path().join(rel);
        if let Some(parent) = path.parent() {
            std::fs::create_dir_all(parent).expect("the folder is made");
        }
        std::fs::write(path, bytes).expect("the file is written");
    }

    fn git(&self, args: &[&str]) {
        let out = Command::new("git")
            .arg("-C")
            .arg(self.path())
            .args(args)
            .output()
            .expect("git is on PATH in the test environment");
        assert!(out.status.success(), "git {args:?}: {out:?}");
    }

    fn keys(&self) -> KeyStore {
        KeyStore::in_store(self.store.path())
    }

    fn body(&self) -> Body {
        let bytes = std::fs::read(self.path().join(FILE_NAME)).expect("the vault reads");
        let identity = self.keys().identity(self.path()).expect("the store reads");
        format::read_body(&bytes, &identity.expect("the vault is open")).expect("the body reads")
    }

    /// The contents of the versions the vault keeps of `rel`, oldest first.
    fn versions(&self, rel: &str) -> Vec<Vec<u8>> {
        let body = self.body();
        let entry = body.entries.iter().find(|e| e.path == rel);
        let versions = entry.expect("the vault keeps the file").versions.iter();
        versions.map(|v| v.content.clone()).collect()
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

/// Polls `done` for up to ten seconds.
async fn wait_for(done: impl Fn() -> bool) {
    for _ in 0..200 {
        if done() {
            return;
        }
        tokio::time::sleep(Duration::from_millis(50)).await;
    }
}

/// The reply equals the shared reply file the UI tests read, once the time of each last
/// version, which is the time of the test run, is set to the file's time.
fn assert_shared(reply: &Value, fixture: &str) {
    let mut reply = reply.clone();
    if let Some(list) = reply.get_mut("entries").and_then(Value::as_array_mut) {
        for entry in list {
            let last = entry["last"].as_str().expect("a last version");
            last.parse::<jiff::Timestamp>().expect("an RFC 3339 time");
            entry["last"] = json!(TIME);
        }
    }
    let shared: Value = serde_json::from_str(fixture).expect("the fixture is JSON");
    assert_eq!(reply, shared, "the reply differs from its shared fixture");
}

#[tokio::test(flavor = "multi_thread")]
async fn one_content_change_gives_one_version_after_the_debounce() {
    let scene = Scene::with_vault("correct-horse-vault-capture-burst");
    scene.write("app.env", b"v0");
    assert_ok(&scene.add("app.env"));
    let capture = scene.capture();
    capture.follow(scene.path());
    for n in 1..=5 {
        scene.write("app.env", format!("v{n}").as_bytes());
        tokio::time::sleep(Duration::from_millis(40)).await;
    }
    wait_for(|| scene.versions("app.env").len() > 1).await;
    tokio::time::sleep(SETTLE).await;
    assert_eq!(scene.versions("app.env"), [b"v0".to_vec(), b"v5".to_vec()]);
}

#[tokio::test(flavor = "multi_thread")]
async fn a_touch_with_no_content_change_gives_no_version() {
    let scene = Scene::with_vault("correct-horse-vault-capture-touch");
    scene.write("app.env", b"the same bytes");
    assert_ok(&scene.add("app.env"));
    let capture = scene.capture();
    capture.follow(scene.path());
    let file = std::fs::File::options()
        .write(true)
        .open(scene.path().join("app.env"))
        .expect("the file opens");
    let later = SystemTime::now() + Duration::from_secs(3600);
    file.set_modified(later).expect("the time is set");
    drop(file);
    tokio::time::sleep(SETTLE).await;
    assert_eq!(scene.versions("app.env"), [b"the same bytes".to_vec()]);
}

#[tokio::test(flavor = "multi_thread")]
async fn a_change_while_the_daemon_was_stopped_is_captured_at_start() {
    let scene = Scene::with_vault("correct-horse-vault-capture-start");
    scene.write("config/app.env", b"before");
    assert_ok(&scene.add("config/app.env"));
    scene.write("config/app.env", b"while stopped");
    scene.capture().catch_up();
    let kept = scene.versions("config/app.env");
    assert_eq!(kept, [b"before".to_vec(), b"while stopped".to_vec()]);
}

#[test]
fn adding_a_tracked_file_warns_with_add_to_gitignore() {
    let scene = Scene::new();
    scene.git(&["init", "-q"]);
    scene.write("config/app.env", b"TOKEN=1\n");
    scene.git(&["add", "config/app.env"]);
    scene.create("correct-horse-vault-capture-tracked");
    let reply = scene.add("config/app.env");
    let warning = json!({ "kind": "tracked", "path": "config/app.env" });
    let warnings = reply["warnings"].as_array().expect("a list of warnings");
    assert!(warnings.contains(&warning), "{reply}");
    assert_shared(
        &reply,
        include_str!("../../../ui-tests/fixtures/vault.add.json"),
    );
}

#[test]
fn an_ignored_vault_file_gives_no_warning() {
    let scene = Scene::new();
    scene.git(&["init", "-q"]);
    scene.write(".gitignore", format!("{FILE_NAME}\n").as_bytes());
    scene.create("correct-horse-vault-capture-ignored");
    let reply = scene.run(VaultVerb::State, &json!({ "repo": "demo" }));
    assert_ok(&reply);
    assert_eq!(
        reply["warnings"],
        json!([]),
        "git keeps the vault out: {reply}"
    );
}

#[tokio::test(flavor = "multi_thread")]
async fn a_full_vault_is_an_attention_item() {
    let scene = Scene::new();
    let mut body = Body::default();
    let big = vec![b'x'; usize::try_from(ENTRY_LIMIT).expect("2 MB fits")];
    let file = |content| Snapshot {
        content,
        executable: false,
        time: TIME,
    };
    for n in 0..10 {
        entries::add(&mut body, &format!("big-{n}.bin"), file(&big)).expect("it fits");
    }
    entries::add(&mut body, "grow.txt", file(b"")).expect("an empty file fits");
    let created = format::create("correct-horse-vault-capture-full", &body).expect("create");
    std::fs::write(scene.path().join(FILE_NAME), created.bytes).expect("the vault is written");
    scene
        .keys()
        .keep(scene.path(), &created.identity)
        .expect("the vault is open");
    scene.write("grow.txt", b"one more byte");

    scene.capture().follow(scene.path());

    let runs = RunsRead {
        vault_full: full_vaults(),
        ..RunsRead::default()
    };
    let items = attention::list(&[], &runs, &|_| false);
    assert_eq!(items.len(), 1, "{items:?}");
    let item = items.first().expect("one item");
    assert_eq!(item.kind, Kind::VaultFull);
    let canonical = std::fs::canonicalize(scene.path()).expect("the checkout resolves");
    assert_eq!(item.id, format!("vault:{}", keystore::vault_id(&canonical)));
    assert_eq!(item.detail.as_deref(), Some("grow.txt"));
    assert!(!item.dismissable);
    assert_eq!(scene.versions("grow.txt"), [Vec::<u8>::new()]);
}

/// The log of the current thread, as text.
#[derive(Clone, Default)]
struct Written(Arc<Mutex<Vec<u8>>>);

impl std::io::Write for Written {
    fn write(&mut self, buf: &[u8]) -> std::io::Result<usize> {
        self.0.lock().expect("the log").extend_from_slice(buf);
        Ok(buf.len())
    }
    fn flush(&mut self) -> std::io::Result<()> {
        Ok(())
    }
}

impl<'a> tracing_subscriber::fmt::MakeWriter<'a> for Written {
    type Writer = Self;
    fn make_writer(&'a self) -> Self {
        self.clone()
    }
}

#[test]
fn no_log_line_of_a_capture_carries_content() {
    const MARKER: &str = "correct-horse-vault-capture-marker";
    let runtime = tokio::runtime::Runtime::new().expect("a runtime");
    let _entered = runtime.enter();
    let written = Written::default();
    let subscriber = tracing_subscriber::fmt()
        .with_writer(written.clone())
        .with_ansi(false)
        .with_max_level(tracing::Level::TRACE)
        .finish();
    let _log = tracing::subscriber::set_default(subscriber);
    tracing::callsite::rebuild_interest_cache();

    let scene = Scene::with_vault("correct-horse-vault-capture-log");
    scene.write("secret.env", format!("A={MARKER}-1").as_bytes());
    assert_ok(&scene.add("secret.env"));
    scene.write("secret.env", format!("A={MARKER}-2").as_bytes());
    scene.capture().follow(scene.path());

    assert_eq!(scene.versions("secret.env").len(), 2);
    let log = String::from_utf8_lossy(&written.0.lock().expect("the log")).into_owned();
    assert!(
        log.contains("secret.env"),
        "the capture logged nothing: {log}"
    );
    assert!(!log.contains(MARKER), "a log line holds the content: {log}");
}

#[test]
fn the_entry_verbs_reply_their_shared_fixtures() {
    let scene = Scene::new();
    scene.git(&["init", "-q"]);
    scene.create("correct-horse-vault-capture-fixtures");
    scene.write("config/app.env", b"TOKEN=1\n");
    let added = scene.add("config/app.env");
    let listed = scene.run(VaultVerb::List, &json!({ "repo": "demo" }));
    assert_eq!(added, listed);
    assert_shared(
        &listed,
        include_str!("../../../ui-tests/fixtures/vault.list.json"),
    );
    let ignore = json!({ "repo": "demo", "path": "config/app.env" });
    for _ in 0..2 {
        assert_shared(
            &scene.run(VaultVerb::Ignore, &ignore),
            include_str!("../../../ui-tests/fixtures/vault.ignore.json"),
        );
    }
    let gitignore = std::fs::read_to_string(scene.path().join(".gitignore")).expect("it reads");
    assert_eq!(gitignore, "/config/app.env\n");
    let removed = scene.run(VaultVerb::Remove, &ignore);
    assert_shared(
        &removed,
        include_str!("../../../ui-tests/fixtures/vault.remove.json"),
    );
    assert!(
        scene.path().join("config/app.env").is_file(),
        "the file stays"
    );
    scene.git(&["add", "-f", "--", "config/app.env"]);
    assert_shared(
        &scene.run(VaultVerb::Ignore, &ignore),
        include_str!("../../../ui-tests/fixtures/vault.ignore--tracked.json"),
    );
}

#[tokio::test(flavor = "multi_thread")]
async fn the_list_reply_of_every_state_is_a_shared_fixture() {
    let scene = Scene::with_vault("correct-horse-vault-capture-states");
    scene.write("config/app.env", b"TOKEN=1\n");
    scene.write("big.env", b"big");
    scene.write("gone.env", b"gone");
    for rel in ["config/app.env", "big.env", "gone.env"] {
        assert_ok(&scene.add(rel));
    }
    let too_large = vec![b'x'; usize::try_from(ENTRY_LIMIT).expect("a size") + 1];
    scene.write("big.env", &too_large);
    std::fs::remove_file(scene.path().join("gone.env")).expect("the file goes");
    scene.capture().catch_up();
    let listed = scene.run(VaultVerb::List, &json!({ "repo": "demo" }));
    assert_shared(
        &listed,
        include_str!("../../../ui-tests/fixtures/vault.list--three.json"),
    );
}

/// A vault at `checkout` that keeps `path` with the content `old`, open in `scene`'s store; the
/// entry is written in the body as a committed vault from someone else could hold it.
fn vault_keeping(scene: &Scene, checkout: &Path, path: &str, old: &[u8]) {
    let mut body = Body::default();
    let file = Snapshot {
        content: old,
        executable: false,
        time: TIME,
    };
    entries::add(&mut body, path, file).expect("it fits");
    let created = format::create("correct-horse-vault-capture-escape", &body).expect("create");
    std::fs::write(checkout.join(FILE_NAME), created.bytes).expect("the vault is written");
    scene
        .keys()
        .keep(checkout, &created.identity)
        .expect("the vault is open");
}

#[test]
fn an_entry_whose_path_leaves_the_checkout_is_not_read() {
    let runtime = tokio::runtime::Runtime::new().expect("a runtime");
    let _entered = runtime.enter();
    let scene = Scene::new();
    let checkout = scene.path().join("repo");
    std::fs::create_dir(&checkout).expect("the checkout folder");
    scene.write("outside.txt", b"a secret of another folder");
    vault_keeping(&scene, &checkout, "../outside.txt", b"old");

    scene.capture().follow(&checkout);

    let bytes = std::fs::read(checkout.join(FILE_NAME)).expect("the vault reads");
    let identity = scene.keys().identity(&checkout).expect("the store reads");
    let body = format::read_body(&bytes, &identity.expect("open")).expect("the body reads");
    let entry = body.entries.first().expect("the entry stays");
    let kept: Vec<&[u8]> = entry
        .versions
        .iter()
        .map(|v| v.content.as_slice())
        .collect();
    assert_eq!(kept, [b"old".as_slice()]);
}

/// Makes `link` point to the file `target`, or `false` when this computer refuses it.
pub(super) fn link_file(target: &Path, link: &Path) -> bool {
    #[cfg(unix)]
    let made = std::os::unix::fs::symlink(target, link);
    #[cfg(windows)]
    let made = std::os::windows::fs::symlink_file(target, link);
    match made {
        Ok(()) => true,
        Err(e) => {
            eprintln!("skipped: no symbolic link here: {e}");
            false
        }
    }
}

#[test]
fn an_entry_swapped_for_a_link_that_points_out_is_not_followed() {
    let runtime = tokio::runtime::Runtime::new().expect("a runtime");
    let _entered = runtime.enter();
    let scene = Scene::with_vault("correct-horse-vault-capture-link");
    let outside = tempfile::tempdir().expect("a folder outside");
    let target = outside.path().join("secret.txt");
    std::fs::write(&target, b"a secret of another folder").expect("the target");
    scene.write("app.env", b"old");
    assert_ok(&scene.add("app.env"));
    std::fs::remove_file(scene.path().join("app.env")).expect("the file goes");
    if !link_file(&target, &scene.path().join("app.env")) {
        return;
    }
    scene.capture().follow(scene.path());
    assert_eq!(scene.versions("app.env"), [b"old".to_vec()]);
}

#[test]
fn a_file_is_read_up_to_one_byte_past_the_limit() {
    let limit = usize::try_from(ENTRY_LIMIT).expect("2 MB fits");
    let huge = std::io::repeat(b'x').take(ENTRY_LIMIT + 4096);
    let read = read_capped(huge, ENTRY_LIMIT + 4096).expect("it reads");
    assert_eq!(read.len(), limit + 1);
}

#[test]
fn a_vault_file_replaced_since_it_was_read_is_not_overwritten() {
    let dir = tempfile::tempdir().expect("a temp folder");
    let path = dir.path().join(FILE_NAME);
    std::fs::write(&path, b"the vault after a git pull").expect("the vault");
    let written = replace(&path, b"the vault as it was read", b"the new body");
    assert!(written.is_err(), "the write was not dropped");
    let now = std::fs::read(&path).expect("the vault reads");
    assert_eq!(now, b"the vault after a git pull");
    let left = std::fs::read_dir(dir.path())
        .expect("the folder lists")
        .count();
    assert_eq!(left, 1, "the temp file is removed");
    replace(&path, b"the vault after a git pull", b"the new body").expect("it writes");
    assert_eq!(std::fs::read(&path).expect("it reads"), b"the new body");
}

#[test]
fn a_path_with_a_control_character_or_a_git_folder_is_refused() {
    let scene = Scene::with_vault("correct-horse-vault-capture-bad-path");
    scene.write("sub/config", b"x");
    let bad = [
        "a\nb.env",
        "a\rb.env",
        "a\u{7}b.env",
        ".GIT/config",
        "sub/.git/config",
        "sub/.Git./config",
    ];
    for path in bad {
        let reply = scene.run(VaultVerb::Add, &json!({ "repo": "demo", "path": path }));
        assert_eq!(
            reply["failure"]["code"], "vault-bad-path",
            "{path:?}: {reply}"
        );
    }
    assert_ok(&scene.add("sub/config"));
}
