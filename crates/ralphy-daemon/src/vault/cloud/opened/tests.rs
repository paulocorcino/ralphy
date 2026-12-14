use std::collections::BTreeMap;
use std::path::Path;
use std::time::{Duration, Instant};

use ralphy_cloud_storage::{CloudStorage, InMemory, Space};
use serde_json::json;

use super::super::super::verbs::{run_at, VaultVerb};
use super::super::send;
use super::{CopyError, EntryRestored, OpenedCopies, OPENED_FOR};

const PASSWORD: &str = "cloud-opened-test-password";
const SECRET: &[u8] = b"API_KEY=from-the-cloud\n";

/// A provider holding one version of a vault whose one entry is `.env`; the copy and the
/// version name.
struct Scene {
    storage: InMemory,
    copy: String,
    version: String,
    _source: tempfile::TempDir,
    _store: tempfile::TempDir,
}

fn scene() -> Scene {
    let source = tempfile::tempdir().expect("a temp checkout");
    let store = tempfile::tempdir().expect("a temp store");
    let now = jiff::Timestamp::now();
    let payload = json!({ "password": PASSWORD, "confirm": PASSWORD });
    let made = run_at(
        VaultVerb::Create,
        source.path(),
        store.path(),
        &payload,
        now,
    );
    assert_eq!(made["status"], "ok", "{made}");
    std::fs::write(source.path().join(".env"), SECRET).expect("a file");
    let added = run_at(
        VaultVerb::Add,
        source.path(),
        store.path(),
        &json!({ "path": ".env" }),
        now,
    );
    assert_eq!(added["status"], "ok", "{added}");
    let storage = InMemory::new();
    storage.connect().expect("the in-memory adapter connects");
    send(&storage, source.path(), store.path(), "Host-A", now).expect("a send");
    let space = Space::new("vaults").expect("the vaults space");
    let all = storage.list(&space, "").expect("a list");
    let key = all
        .iter()
        .map(|o| o.key.as_str())
        .find(|k| k.contains("/versions/"))
        .expect("a version");
    let (copy, version) = key.split_once("/versions/").expect("a version key");
    Scene {
        copy: copy.to_owned(),
        version: version.to_owned(),
        storage,
        _source: source,
        _store: store,
    }
}

/// Every file under `dir` with its bytes.
fn files(dir: &Path) -> BTreeMap<String, Vec<u8>> {
    let mut all = BTreeMap::new();
    for entry in std::fs::read_dir(dir).expect("a folder") {
        let path = entry.expect("an entry").path();
        if path.is_dir() {
            all.extend(files(&path));
        } else {
            all.insert(
                path.display().to_string(),
                std::fs::read(&path).expect("a file"),
            );
        }
    }
    all
}

/// A checkout with one file of its own.
fn target() -> tempfile::TempDir {
    let dir = tempfile::tempdir().expect("a temp checkout");
    std::fs::write(dir.path().join("README.md"), b"mine").expect("a file");
    dir
}

#[test]
fn an_opened_copy_writes_nothing() {
    let s = scene();
    let target = target();
    let before = files(target.path());
    let opened = OpenedCopies::default();
    let at = (s.copy.as_str(), s.version.as_str());
    let entries = opened
        .open(&s.storage, at, PASSWORD, Instant::now())
        .expect("the copy opens");
    let paths: Vec<&str> = entries.iter().map(|e| e.path.as_str()).collect();
    assert_eq!(paths, [".env"]);
    assert_eq!(entries[0].size, u64::try_from(SECRET.len()).ok());
    assert_eq!(files(target.path()), before);
}

#[test]
fn a_wrong_password_opens_no_copy() {
    let s = scene();
    let target = target();
    let opened = OpenedCopies::default();
    let at = (s.copy.as_str(), s.version.as_str());
    let now = Instant::now();
    let refused = opened.open(&s.storage, at, "not-the-password-at-all", now);
    assert!(
        matches!(refused, Err(CopyError::WrongPassword)),
        "{refused:?}"
    );
    let restored = opened.restore_entry(target.path(), at, (".env", false), now);
    assert!(matches!(restored, Err(CopyError::NotOpen)), "{restored:?}");
}

#[test]
fn an_entry_of_an_opened_copy_lands_in_the_chosen_checkout() {
    let s = scene();
    let target = target();
    let mut expected = files(target.path());
    let opened = OpenedCopies::default();
    let at = (s.copy.as_str(), s.version.as_str());
    let now = Instant::now();
    opened
        .open(&s.storage, at, PASSWORD, now)
        .expect("the copy opens");
    let restored = opened
        .restore_entry(target.path(), at, (".env", false), now)
        .expect("a restore");
    assert!(matches!(restored, EntryRestored::Written));
    let env = target.path().join(".env");
    expected.insert(env.display().to_string(), SECRET.to_vec());
    assert_eq!(files(target.path()), expected);
}

#[test]
fn an_opened_copy_is_forgotten_after_15_minutes() {
    assert_eq!(OPENED_FOR, Duration::from_mins(15));
    let s = scene();
    let target = target();
    let opened = OpenedCopies::default();
    let at = (s.copy.as_str(), s.version.as_str());
    let start = Instant::now();
    opened
        .open(&s.storage, at, PASSWORD, start)
        .expect("the copy opens");
    let used = (start + OPENED_FOR)
        .checked_sub(Duration::from_secs(1))
        .expect("a later time");
    opened
        .restore_entry(target.path(), at, (".env", true), used)
        .expect("a use inside the window");
    let still = (used + OPENED_FOR)
        .checked_sub(Duration::from_secs(1))
        .expect("a later time");
    opened
        .restore_entry(target.path(), at, (".env", true), still)
        .expect("a use keeps the copy open");
    let late = still + OPENED_FOR;
    let forgotten = opened.restore_entry(target.path(), at, (".env", true), late);
    assert!(
        matches!(forgotten, Err(CopyError::NotOpen)),
        "{forgotten:?}"
    );
}
