//! The send after each change runs only on a daemon with a connection of its own.

use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::Arc;
use std::time::Duration;

use ralphy_cloud_storage::{
    CloudStorage, Connection, InMemory, Key, Meta, Object, Space, StorageError,
};
use serde_json::json;

use super::super::super::verbs::{run, VaultVerb};
use super::super::read_states;
use super::Scheduler;

const PASSWORD: &str = "schedule-test-password";
const TEST_DELAY: Duration = Duration::from_millis(50);
/// Long enough after the delay for a send that should not come.
const QUIET_AFTER: Duration = Duration::from_millis(400);

/// A storage provider in memory that counts its `status` calls.
#[derive(Debug, Default)]
struct CountsStatus {
    inner: InMemory,
    statuses: AtomicUsize,
}

impl CloudStorage for CountsStatus {
    fn connect(&self) -> Result<Connection, StorageError> {
        self.inner.connect()
    }
    fn disconnect(&self) -> Result<(), StorageError> {
        self.inner.disconnect()
    }
    fn status(&self) -> Result<Connection, StorageError> {
        self.statuses.fetch_add(1, Ordering::SeqCst);
        self.inner.status()
    }
    fn create(&self, s: &Space, k: &Key, b: &[u8], m: &Meta) -> Result<Object, StorageError> {
        self.inner.create(s, k, b, m)
    }
    fn list(&self, space: &Space, prefix: &str) -> Result<Vec<Object>, StorageError> {
        self.inner.list(space, prefix)
    }
    fn get(&self, space: &Space, key: &Key) -> Result<Vec<u8>, StorageError> {
        self.inner.get(space, key)
    }
    fn stat(&self, space: &Space, key: &Key) -> Result<Option<Object>, StorageError> {
        self.inner.stat(space, key)
    }
    fn delete(&self, space: &Space, key: &Key) -> Result<(), StorageError> {
        self.inner.delete(space, key)
    }
}

/// A store with a vault in `checkout` and the vault space on.
fn vault_in(store: &std::path::Path, checkout: &std::path::Path) {
    let payload = json!({ "password": PASSWORD, "confirm": PASSWORD });
    let made = run(VaultVerb::Create, checkout, store, &payload);
    assert_eq!(made["status"], "ok", "{made}");
    super::super::set_vault_space(store, true).expect("the switch is on");
}

#[tokio::test]
async fn one_send_asks_the_provider_its_status_once() {
    let store = tempfile::tempdir().expect("a temp store");
    let checkout = tempfile::tempdir().expect("a temp checkout");
    vault_in(store.path(), checkout.path());
    let port = Arc::new(CountsStatus::default());
    port.connect().expect("the in-memory adapter connects");
    let storage: Arc<dyn CloudStorage> = Arc::<CountsStatus>::clone(&port);
    let scheduler = Scheduler::new(storage, store.path(), "host".to_owned(), TEST_DELAY)
        .expect("a scheduler in the test runtime");

    scheduler.fire(checkout.path(), jiff::Timestamp::now());
    assert_eq!(port.statuses.load(Ordering::SeqCst), 1);
    let space = Space::new("vaults").expect("the vaults space");
    assert!(
        !port.list(&space, "").expect("a list").is_empty(),
        "the vault is sent"
    );
}

#[tokio::test(flavor = "multi_thread")]
async fn a_daemon_with_no_connection_sends_nothing_after_a_change() {
    let store = tempfile::tempdir().expect("a temp store");
    let checkout = tempfile::tempdir().expect("a temp checkout");
    vault_in(store.path(), checkout.path());
    let port = Arc::new(InMemory::new());
    let storage: Arc<dyn CloudStorage> = Arc::<InMemory>::clone(&port);
    let scheduler = Scheduler::new(storage, store.path(), "host".to_owned(), TEST_DELAY)
        .expect("a scheduler in the test runtime");

    scheduler.changed(checkout.path());
    tokio::time::sleep(QUIET_AFTER).await;
    port.connect().expect("the in-memory adapter connects");
    let space = Space::new("vaults").expect("the vaults space");
    let sent = port.list(&space, "").expect("a list");
    assert!(sent.is_empty(), "{sent:?}");
    let states = read_states(store.path());
    let recorded: Vec<_> = states.vaults.values().collect();
    assert_eq!(recorded.len(), 1, "{recorded:?}");
    assert_eq!(recorded[0].sent_at, None, "{recorded:?}");
    assert!(recorded[0].pending_since.is_some(), "{recorded:?}");
}
