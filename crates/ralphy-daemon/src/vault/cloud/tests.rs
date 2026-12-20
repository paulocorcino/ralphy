use std::path::Path;
use std::sync::atomic::{AtomicU8, Ordering};
use std::sync::Arc;
use std::time::Duration;

use ralphy_cloud_storage::{
    CloudStorage, Connection, InMemory, Key, Meta, Object, Space, StorageError,
};
use serde_json::{json, Value};

use super::super::access::{refusal, VaultCaller};
use super::super::verbs::{run_at, run_with_cloud, VaultVerb};
use super::super::FILE_NAME;
use super::schedule::Scheduler;
use super::send;
use crate::attention::{cloud, AttentionRequest, Kind};
use crate::DaemonFailure;

const PASSWORD: &str = "cloud-send-test-password";
const HOST: &str = "Test-Host";

/// A temp daemon store and a temp checkout with a new, open vault.
fn vault() -> (tempfile::TempDir, tempfile::TempDir) {
    let store = tempfile::tempdir().expect("a temp store");
    let checkout = tempfile::tempdir().expect("a temp checkout");
    let payload = json!({ "password": PASSWORD, "confirm": PASSWORD });
    let now = jiff::Timestamp::now();
    let made = run_at(
        VaultVerb::Create,
        checkout.path(),
        store.path(),
        &payload,
        now,
    );
    assert_eq!(made["status"], "ok", "{made}");
    (store, checkout)
}

fn connected() -> InMemory {
    let storage = InMemory::new();
    storage.connect().expect("the in-memory adapter connects");
    storage
}

fn vault_id(checkout: &Path) -> String {
    let bytes = std::fs::read(checkout.join(FILE_NAME)).expect("the vault file");
    let id = super::format::vault_id(&bytes).expect("a vault header");
    id.expect("a version 2 vault").to_string()
}

fn at(text: &str) -> jiff::Timestamp {
    text.parse().expect("a test time")
}

fn versions(storage: &InMemory, id: &str) -> Vec<Object> {
    let space = Space::new("vaults").expect("the vaults space");
    let all = storage
        .list(&space, &format!("{id}/versions/"))
        .expect("a list");
    all
}

fn metas(storage: &InMemory, id: &str) -> Vec<Object> {
    let space = Space::new("vaults").expect("the vaults space");
    storage
        .list(&space, &format!("{id}/meta.json"))
        .expect("a list")
}

fn state(storage: Option<&dyn CloudStorage>, store: &Path, checkout: &Path) -> Value {
    let reply = run_with_cloud(VaultVerb::State, checkout, store, &json!({}), storage);
    assert_eq!(reply["status"], "ok", "{reply}");
    reply["cloud"].clone()
}

#[test]
fn send_now_creates_a_version_and_meta_json() {
    let (store, checkout) = vault();
    let storage = connected();
    let now = at("2026-12-13T10:20:30Z");
    send(&storage, checkout.path(), store.path(), HOST, now).expect("a send");

    let id = vault_id(checkout.path());
    assert_eq!(metas(&storage, &id).len(), 1);
    let versions = versions(&storage, &id);
    assert_eq!(versions.len(), 1);
    let key = versions[0].key.as_str();
    let name = key.rsplit('/').next().expect("a file name");
    let random = name
        .strip_prefix("20261213T102030Z-test-host-")
        .and_then(|rest| rest.strip_suffix(".vault"))
        .unwrap_or_else(|| panic!("{key} is not <utc>-<host>-<random>.vault"));
    assert_eq!(random.len(), 8, "{key}");
    assert!(random
        .bytes()
        .all(|b| b.is_ascii_hexdigit() && !b.is_ascii_uppercase()));
    let space = Space::new("vaults").expect("the vaults space");
    let sent = storage
        .get(&space, &versions[0].key)
        .expect("the version bytes");
    let file = std::fs::read(checkout.path().join(FILE_NAME)).expect("the vault file");
    assert_eq!(sent, file);
}

#[test]
fn a_second_send_adds_a_version_and_keeps_one_meta_json() {
    let (store, checkout) = vault();
    let storage = connected();
    send(
        &storage,
        checkout.path(),
        store.path(),
        HOST,
        at("2026-12-13T10:00:00Z"),
    )
    .expect("a first send");
    send(
        &storage,
        checkout.path(),
        store.path(),
        HOST,
        at("2026-12-13T11:00:00Z"),
    )
    .expect("a second send");

    let id = vault_id(checkout.path());
    assert_eq!(metas(&storage, &id).len(), 1);
    let versions = versions(&storage, &id);
    assert_eq!(versions.len(), 2);
    let name = |o: &Object| {
        o.key
            .as_str()
            .rsplit('/')
            .next()
            .unwrap_or_default()
            .to_owned()
    };
    assert_eq!(versions[0].meta.get("parent"), Some(""));
    assert_eq!(
        versions[1].meta.get("parent"),
        Some(name(&versions[0]).as_str())
    );
    assert_eq!(versions[1].meta.get("host"), Some("test-host"));
}

#[test]
fn the_vault_state_shows_the_send() {
    let (store, checkout) = vault();
    let storage = connected();
    let now = at("2026-12-13T12:00:00Z");
    send(&storage, checkout.path(), store.path(), HOST, now).expect("a send");

    let cloud = state(Some(&storage), store.path(), checkout.path());
    assert_eq!(cloud["available"], true);
    assert_eq!(cloud["vault_id"], vault_id(checkout.path()).as_str());
    assert_eq!(cloud["state"], "sent");
    assert_eq!(cloud["sent_at"], now.to_string().as_str());
    assert_eq!(cloud["error"], Value::Null);
}

/// A storage provider that cannot be reached.
#[derive(Debug)]
struct Unreachable;

fn unreachable<T>() -> Result<T, StorageError> {
    Err(StorageError::Unreachable(
        "no route to the provider".to_owned(),
    ))
}

impl CloudStorage for Unreachable {
    fn connect(&self) -> Result<Connection, StorageError> {
        unreachable()
    }
    fn disconnect(&self) -> Result<(), StorageError> {
        unreachable()
    }
    fn status(&self) -> Result<Connection, StorageError> {
        unreachable()
    }
    fn create(&self, _: &Space, _: &Key, _: &[u8], _: &Meta) -> Result<Object, StorageError> {
        unreachable()
    }
    fn list(&self, _: &Space, _: &str) -> Result<Vec<Object>, StorageError> {
        unreachable()
    }
    fn get(&self, _: &Space, _: &Key) -> Result<Vec<u8>, StorageError> {
        unreachable()
    }
    fn stat(&self, _: &Space, _: &Key) -> Result<Option<Object>, StorageError> {
        unreachable()
    }
    fn delete(&self, _: &Space, _: &Key) -> Result<(), StorageError> {
        unreachable()
    }
}

#[test]
fn a_failed_send_is_shown_as_failed() {
    let (store, checkout) = vault();
    let before = std::fs::read(checkout.path().join(FILE_NAME)).expect("the vault file");
    send(
        &Unreachable,
        checkout.path(),
        store.path(),
        HOST,
        at("2026-12-13T12:00:00Z"),
    )
    .expect("a failed send is recorded");

    let cloud = state(Some(&Unreachable), store.path(), checkout.path());
    assert_eq!(cloud["state"], "failed");
    let error = cloud["error"].as_str().expect("a plain error");
    assert!(error.contains("cannot be reached"), "{error}");
    let after = std::fs::read(checkout.path().join(FILE_NAME)).expect("the vault file");
    assert_eq!(before, after);
}

#[test]
fn a_bearer_cannot_send_a_vault() {
    let refused = refusal(VaultVerb::CloudSend, VaultCaller::Bearer, true);
    assert_eq!(refused, Some(DaemonFailure::VaultOperatorOnly));
}

#[test]
fn without_a_provider_the_cloud_is_not_available() {
    let (store, checkout) = vault();
    let cloud = state(None, store.path(), checkout.path());
    assert_eq!(cloud["available"], false);
    assert_eq!(cloud["state"], "none");
}

#[test]
fn the_label_never_carries_a_credential_of_the_origin() {
    use super::without_credentials;
    assert_eq!(
        without_credentials("https://user:secret-token@github.com/o/r.git"),
        "https://github.com/o/r.git"
    );
    assert_eq!(
        without_credentials("https://github.com/o/r.git"),
        "https://github.com/o/r.git"
    );
    assert_eq!(
        without_credentials("git@github.com:o/r.git"),
        "git@github.com:o/r.git"
    );
    assert_eq!(
        without_credentials("https://host/path/a@b"),
        "https://host/path/a@b"
    );
}

/// Two sent vaults: each copy has its `meta.json` and one version.
fn two_copies(storage: &InMemory) -> (String, String) {
    let mut ids = Vec::new();
    for _ in 0..2 {
        let (store, checkout) = vault();
        let now = at("2026-12-13T10:00:00Z");
        send(storage, checkout.path(), store.path(), HOST, now).expect("a send");
        ids.push(vault_id(checkout.path()));
    }
    (ids.remove(0), ids.remove(0))
}

fn objects(storage: &InMemory, id: &str) -> usize {
    let space = Space::new("vaults").expect("the vaults space");
    storage
        .list(&space, &format!("{id}/"))
        .expect("a list")
        .len()
}

#[test]
fn delete_removes_only_that_cloud_copy() {
    let storage = connected();
    let (gone, kept) = two_copies(&storage);
    assert_eq!(objects(&storage, &gone), 2);
    let deleted = super::delete_copy(&storage, &gone).expect("a delete");
    assert_eq!(deleted, 2);
    assert_eq!(objects(&storage, &gone), 0);
    assert_eq!(objects(&storage, &kept), 2);
}

#[test]
fn a_deleted_copy_is_not_found() {
    let storage = connected();
    let (gone, _kept) = two_copies(&storage);
    super::delete_copy(&storage, &gone).expect("a first delete");
    let again = super::delete_copy(&storage, &gone);
    assert!(
        matches!(again, Err(super::CopyError::NotFound)),
        "{again:?}"
    );
    let bad = super::delete_copy(&storage, "../other");
    assert!(matches!(bad, Err(super::CopyError::BadName)), "{bad:?}");
}

/// What the next calls of a [`Switchable`] port do.
const WORKS: u8 = 0;
const UNREACHABLE: u8 = 1;
const QUOTA_FULL: u8 = 2;

/// An in-memory provider whose writes fail as `mode` says.
#[derive(Debug, Default)]
struct Switchable {
    inner: InMemory,
    mode: AtomicU8,
}

impl Switchable {
    fn failing(&self) -> Result<(), StorageError> {
        match self.mode.load(Ordering::SeqCst) {
            UNREACHABLE => unreachable(),
            QUOTA_FULL => Err(StorageError::QuotaFull),
            _ => Ok(()),
        }
    }
}

impl CloudStorage for Switchable {
    fn connect(&self) -> Result<Connection, StorageError> {
        self.inner.connect()
    }
    fn disconnect(&self) -> Result<(), StorageError> {
        self.inner.disconnect()
    }
    fn status(&self) -> Result<Connection, StorageError> {
        self.inner.status()
    }
    fn create(&self, s: &Space, k: &Key, b: &[u8], m: &Meta) -> Result<Object, StorageError> {
        self.failing()?;
        self.inner.create(s, k, b, m)
    }
    fn list(&self, s: &Space, prefix: &str) -> Result<Vec<Object>, StorageError> {
        self.inner.list(s, prefix)
    }
    fn get(&self, s: &Space, k: &Key) -> Result<Vec<u8>, StorageError> {
        self.inner.get(s, k)
    }
    fn stat(&self, s: &Space, k: &Key) -> Result<Option<Object>, StorageError> {
        self.inner.stat(s, k)
    }
    fn delete(&self, s: &Space, k: &Key) -> Result<(), StorageError> {
        self.inner.delete(s, k)
    }
}

const TEST_DELAY: Duration = Duration::from_millis(50);
/// Long enough after the delay for a send that should not come.
const QUIET_AFTER: Duration = Duration::from_millis(400);

/// A vault, a connected port and a scheduler over them, with the vault space `on` or off.
fn scheduled(
    on: bool,
) -> (
    tempfile::TempDir,
    tempfile::TempDir,
    Arc<Switchable>,
    Arc<Scheduler>,
) {
    let (store, checkout) = vault();
    let port = Arc::new(Switchable::default());
    port.connect().expect("the in-memory adapter connects");
    super::set_vault_space(store.path(), on).expect("the switch is written");
    let storage: Arc<dyn CloudStorage> = Arc::<Switchable>::clone(&port);
    let scheduler = Scheduler::new(storage, store.path(), HOST.to_owned(), TEST_DELAY)
        .expect("a scheduler in the test runtime");
    (store, checkout, port, scheduler)
}

pub(super) async fn until(what: &str, done: impl Fn() -> bool) {
    let deadline = std::time::Instant::now() + Duration::from_secs(10);
    while !done() {
        assert!(std::time::Instant::now() < deadline, "timed out: {what}");
        tokio::time::sleep(Duration::from_millis(10)).await;
    }
}

/// The attention request of the vault `id`, if its last send failed.
fn request_of(id: &str) -> Option<AttentionRequest> {
    let problems = crate::vault::send_problems(Path::new("no-store"), Path::new("no-registry"));
    let mine = problems.into_iter().filter(|p| p.vault_id == id).collect();
    let located = cloud::located(&Vec::new(), mine);
    located.first().map(cloud::request)
}

#[tokio::test(flavor = "multi_thread")]
async fn no_vault_is_sent_while_the_space_is_off() {
    let (_store, checkout, port, scheduler) = scheduled(false);
    scheduler.changed(checkout.path());
    tokio::time::sleep(QUIET_AFTER).await;
    let id = vault_id(checkout.path());
    assert_eq!(versions(&port.inner, &id).len(), 0);
    assert_eq!(metas(&port.inner, &id).len(), 0);
}

#[tokio::test(flavor = "multi_thread")]
async fn captures_within_the_delay_send_once() {
    let (_store, checkout, port, scheduler) = scheduled(true);
    for _ in 0..3 {
        scheduler.changed(checkout.path());
        tokio::time::sleep(Duration::from_millis(10)).await;
    }
    let id = vault_id(checkout.path());
    let early = versions(&port.inner, &id).len();
    assert_eq!(early, 0, "sent before the delay");
    until("one send", || versions(&port.inner, &id).len() == 1).await;
    tokio::time::sleep(QUIET_AFTER).await;
    assert_eq!(versions(&port.inner, &id).len(), 1);
}

#[tokio::test(flavor = "multi_thread")]
async fn an_excluded_vault_is_never_sent() {
    let (store, checkout, port, scheduler) = scheduled(true);
    send(
        port.as_ref(),
        checkout.path(),
        store.path(),
        HOST,
        at("2026-12-13T10:00:00Z"),
    )
    .expect("a first send");
    let payload = json!({ "excluded": true });
    let storage: &dyn CloudStorage = port.as_ref();
    let reply = run_with_cloud(
        VaultVerb::CloudExclude,
        checkout.path(),
        store.path(),
        &payload,
        Some(storage),
    );
    assert_eq!(reply["status"], "ok", "{reply}");
    assert_eq!(reply["cloud"]["excluded"], true, "{reply}");

    scheduler.changed(checkout.path());
    tokio::time::sleep(QUIET_AFTER).await;
    let id = vault_id(checkout.path());
    assert_eq!(versions(&port.inner, &id).len(), 1);
    assert_eq!(metas(&port.inner, &id).len(), 1);
}

#[tokio::test(flavor = "multi_thread")]
async fn a_failed_send_raises_a_request_until_a_good_send() {
    let (_store, checkout, port, scheduler) = scheduled(true);
    port.mode.store(UNREACHABLE, Ordering::SeqCst);
    let id = vault_id(checkout.path());
    scheduler.changed(checkout.path());
    until("a request", || request_of(&id).is_some()).await;
    let request = request_of(&id).expect("a request");
    assert_eq!(request.kind, Kind::CloudSendFailed);
    assert!(!request.dismissable);
    let detail = request.detail.unwrap_or_default();
    let folder = checkout
        .path()
        .file_name()
        .expect("a folder name")
        .to_string_lossy();
    assert!(detail.contains(folder.as_ref()), "{detail}");
    assert!(detail.contains("cannot be reached"), "{detail}");

    port.mode.store(WORKS, Ordering::SeqCst);
    scheduler.changed(checkout.path());
    until("the request clears", || request_of(&id).is_none()).await;
    assert_eq!(versions(&port.inner, &id).len(), 1);
}

#[tokio::test(flavor = "multi_thread")]
async fn a_full_quota_raises_its_own_request() {
    let (_store, checkout, port, scheduler) = scheduled(true);
    port.mode.store(QUOTA_FULL, Ordering::SeqCst);
    let id = vault_id(checkout.path());
    scheduler.changed(checkout.path());
    until("a request", || request_of(&id).is_some()).await;
    let request = request_of(&id).expect("a request");
    assert_eq!(request.kind, Kind::CloudQuotaFull);
    let detail = request.detail.unwrap_or_default();
    assert!(detail.contains("the Google Drive is full"), "{detail}");

    port.mode.store(WORKS, Ordering::SeqCst);
    scheduler.changed(checkout.path());
    until("the request clears", || request_of(&id).is_none()).await;
}

#[test]
fn a_bearer_cannot_exclude_a_vault() {
    let refused = refusal(VaultVerb::CloudExclude, VaultCaller::Bearer, true);
    assert_eq!(refused, Some(DaemonFailure::VaultOperatorOnly));
}
