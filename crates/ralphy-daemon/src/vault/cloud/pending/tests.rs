//! A change on a daemon with no connection of its own waits for a send: kept from its first
//! firing, a request after a day, and cleared by a send that carried the vault file.

use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::time::Duration;

use ralphy_cloud_storage::{CloudStorage, InMemory, Space};
use serde_json::json;

use super::super::super::verbs::{run, run_with_cloud, VaultVerb};
use super::super::super::FILE_NAME;
use super::super::for_main::{record_result, Outcome, SendResult};
use super::super::install::install;
use super::super::schedule::Scheduler;
use super::super::{send, send_problems_with, set_vault_space, Problem};
use crate::attention::{cloud, AttentionRequest, Kind};

const PASSWORD: &str = "pending-test-password";
const REPO: &str = "owner/project";

fn at(text: &str) -> jiff::Timestamp {
    text.parse().expect("a test time")
}

/// `hours` before now.
fn hours_ago(hours: i64) -> jiff::Timestamp {
    jiff::Timestamp::now()
        .checked_sub(jiff::SignedDuration::from_hours(hours))
        .expect("a time in range")
}

/// A store whose registry holds `REPO` at `<store>/project`, with a vault there, and the
/// vault space on.
pub(super) fn registered(store: &Path) -> PathBuf {
    let project = store.join("project");
    std::fs::create_dir_all(&project).expect("a project folder");
    let payload = json!({ "password": PASSWORD, "confirm": PASSWORD });
    let made = run(VaultVerb::Create, &project, store, &payload);
    assert_eq!(made["status"], "ok", "{made}");
    let mut repos = crate::registry::RegistryStore::default();
    repos.upsert(REPO, &project.to_string_lossy());
    crate::registry::save_to(&repos, &store.join("repos.toml")).expect("a registry");
    set_vault_space(store, true).expect("the switch is on");
    project
}

/// The timer of the vault of `checkout` ends at `now` on a daemon with no connection.
fn fire_disconnected(store: &Path, checkout: &Path, now: jiff::Timestamp) {
    let storage: Arc<dyn CloudStorage> = Arc::new(InMemory::new());
    let delay = Duration::from_millis(50);
    let scheduler = Scheduler::new(storage, store, "host".to_owned(), delay)
        .expect("a scheduler in the test runtime");
    scheduler.fire(checkout, now);
}

/// A change of the vault of `checkout`: its header and vault id stay, its hash changes.
fn change(checkout: &Path, extra: &[u8]) {
    let path = checkout.join(FILE_NAME);
    let mut bytes = std::fs::read(&path).expect("the vault");
    bytes.extend_from_slice(extra);
    std::fs::write(&path, bytes).expect("write the vault");
}

pub(super) fn cloud_state(store: &Path, checkout: &Path) -> serde_json::Value {
    let reply = run_with_cloud(VaultVerb::State, checkout, store, &json!({}), None);
    assert_eq!(reply["status"], "ok", "{reply}");
    reply["cloud"].clone()
}

pub(super) fn vault_id(store: &Path, checkout: &Path) -> String {
    let id = cloud_state(store, checkout)["vault_id"].clone();
    id.as_str().expect("a vault id").to_owned()
}

/// The `cloud-no-sender` request of the vault `id` in the store `store`, if one is raised,
/// under `REPO`, whose folder is `<store>/project`.
fn no_sender(store: &Path, id: &str) -> Option<(AttentionRequest, PathBuf)> {
    let registry = store.join("repos.toml");
    let mine: Vec<_> = crate::vault::send_problems(store, &registry)
        .into_iter()
        .filter(|p| p.vault_id == id)
        .collect();
    let root = std::fs::canonicalize(store.join("project")).expect("the project folder");
    let located = cloud::located(&vec![(REPO.to_owned(), root)], mine);
    let request = located
        .iter()
        .map(cloud::request)
        .find(|r| r.kind == Kind::CloudNoSender)?;
    Some((request, located[0].problem.checkout.clone()))
}

/// A `sent` result of a main daemon for the vault of `checkout`, for the bytes of `hash`.
fn sent_result(store: &Path, checkout: &Path, hash: String) -> SendResult {
    SendResult {
        vault_id: vault_id(store, checkout),
        hash,
        outcome: Outcome::Sent,
        version: Some("20261214T090000Z-peer-0000abcd.vault".to_owned()),
        at: "2026-12-14T09:00:00Z".to_owned(),
        error: None,
    }
}

pub(super) fn file_hash(checkout: &Path) -> String {
    let bytes = std::fs::read(checkout.join(FILE_NAME)).expect("the vault file");
    super::hash_of(&bytes)
}

#[tokio::test]
async fn a_change_with_no_connection_keeps_pending_since() {
    let store = tempfile::tempdir().expect("a temp store");
    let project = registered(store.path());
    let first = at("2026-12-14T08:00:00Z");
    fire_disconnected(store.path(), &project, first);
    change(&project, b"1");
    fire_disconnected(store.path(), &project, at("2026-12-14T09:00:00Z"));

    let cloud = cloud_state(store.path(), &project);
    assert_eq!(cloud["pending_since"], first.to_string(), "{cloud}");
}

#[tokio::test]
async fn a_change_pending_for_a_day_raises_a_request() {
    let store = tempfile::tempdir().expect("a temp store");
    let project = registered(store.path());
    fire_disconnected(store.path(), &project, hours_ago(24));

    let id = vault_id(store.path(), &project);
    let (request, checkout) = no_sender(store.path(), &id).expect("a cloud-no-sender request");
    assert_eq!(checkout, project);
    assert!(!request.dismissable);
    assert_eq!(request.id, format!("cloud-no-sender:{id}"));
    let reply = json!({ "requests": [request] });
    let volatile = ["/requests/0/id", "/requests/0/since"];
    crate::tests::golden::check("api-attention--cloud-no-sender", reply, &volatile);
}

#[tokio::test]
async fn a_change_pending_under_a_day_raises_none() {
    let store = tempfile::tempdir().expect("a temp store");
    let project = registered(store.path());
    fire_disconnected(store.path(), &project, hours_ago(23));

    let id = vault_id(store.path(), &project);
    assert!(cloud_state(store.path(), &project)["pending_since"].is_string());
    assert!(no_sender(store.path(), &id).is_none());
}

#[tokio::test]
async fn a_result_for_an_older_hash_keeps_the_change_pending() {
    let store = tempfile::tempdir().expect("a temp store");
    let project = registered(store.path());
    let first = at("2026-12-14T08:00:00Z");
    fire_disconnected(store.path(), &project, first);

    let older = sent_result(store.path(), &project, "b".repeat(64));
    record_result(&project, store.path(), &older).expect("a recorded result");
    let cloud = cloud_state(store.path(), &project);
    assert_eq!(cloud["state"], "sent", "{cloud}");
    assert_eq!(cloud["pending_since"], first.to_string(), "{cloud}");
}

#[tokio::test]
async fn a_recorded_send_clears_the_pending_change_and_its_request() {
    let store = tempfile::tempdir().expect("a temp store");
    let project = registered(store.path());
    fire_disconnected(store.path(), &project, hours_ago(25));
    let id = vault_id(store.path(), &project);
    assert!(
        no_sender(store.path(), &id).is_some(),
        "the request before the send"
    );

    let sent = sent_result(store.path(), &project, file_hash(&project));
    record_result(&project, store.path(), &sent).expect("a recorded result");
    let cloud = cloud_state(store.path(), &project);
    assert_eq!(cloud["pending_since"], serde_json::Value::Null, "{cloud}");
    assert!(no_sender(store.path(), &id).is_none());
}

#[tokio::test]
async fn an_install_clears_the_pending_change() {
    let store = tempfile::tempdir().expect("a temp store");
    let project = registered(store.path());
    let storage = InMemory::new();
    storage.connect().expect("the in-memory adapter connects");
    let sent_at = at("2026-12-14T08:00:00Z");
    send(&storage, &project, store.path(), "host", sent_at).expect("a send");
    let id = vault_id(store.path(), &project);
    let space = Space::new("vaults").expect("the vaults space");
    let versions = storage
        .list(&space, &format!("{id}/versions/"))
        .expect("a list");
    let version = versions[0].key.as_str().rsplit('/').next().expect("a name");
    change(&project, b"1");
    fire_disconnected(store.path(), &project, at("2026-12-14T09:00:00Z"));
    assert!(cloud_state(store.path(), &project)["pending_since"].is_string());

    let now = at("2026-12-14T10:00:00Z");
    install(&storage, &project, store.path(), (&id, version), now).expect("an install");
    let cloud = cloud_state(store.path(), &project);
    assert_eq!(cloud["pending_since"], serde_json::Value::Null, "{cloud}");
}

/// A scheduler of the store `store` on `port`, which sends 50 ms after a change.
fn scheduler_on(store: &Path, port: &Arc<InMemory>) -> Arc<Scheduler> {
    let storage: Arc<dyn CloudStorage> = Arc::<InMemory>::clone(port);
    let delay = Duration::from_millis(50);
    Scheduler::new(storage, store, "host".to_owned(), delay)
        .expect("a scheduler in the test runtime")
}

/// Whether the problems of the store `store` with `scheduler` hold a `NoSender` for `id`.
fn waits_for_a_sender(store: &Path, scheduler: &Arc<Scheduler>, id: &str) -> bool {
    let registry = store.join("repos.toml");
    send_problems_with(store, &registry, Some(scheduler))
        .iter()
        .any(|p| p.vault_id == id && p.problem == Problem::NoSender)
}

#[tokio::test(flavor = "multi_thread")]
async fn a_daemon_that_connects_sends_a_waiting_change_and_raises_no_request() {
    let store = tempfile::tempdir().expect("a temp store");
    let project = registered(store.path());
    fire_disconnected(store.path(), &project, hours_ago(25));
    let id = vault_id(store.path(), &project);
    let port = Arc::new(InMemory::new());
    port.connect().expect("the in-memory adapter connects");
    let scheduler = scheduler_on(store.path(), &port);

    assert!(!waits_for_a_sender(store.path(), &scheduler, &id));
    assert!(!waits_for_a_sender(store.path(), &scheduler, &id));
    tokio::time::sleep(Duration::from_millis(400)).await;
    let space = Space::new("vaults").expect("the vaults space");
    let sent = port
        .list(&space, &format!("{id}/versions/"))
        .expect("a list");
    assert_eq!(sent.len(), 1, "{sent:?}");
    let cloud = cloud_state(store.path(), &project);
    assert_eq!(cloud["pending_since"], serde_json::Value::Null, "{cloud}");
}

#[tokio::test(flavor = "multi_thread")]
async fn a_daemon_still_with_no_connection_raises_the_request() {
    let store = tempfile::tempdir().expect("a temp store");
    let project = registered(store.path());
    fire_disconnected(store.path(), &project, hours_ago(25));
    let id = vault_id(store.path(), &project);
    let scheduler = scheduler_on(store.path(), &Arc::new(InMemory::new()));

    assert!(waits_for_a_sender(store.path(), &scheduler, &id));
}
