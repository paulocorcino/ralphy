//! The send after each change runs only on a daemon with a connection of its own.

use std::sync::Arc;
use std::time::Duration;

use ralphy_cloud_storage::{CloudStorage, InMemory, Space};
use serde_json::json;

use super::super::super::verbs::{run, VaultVerb};
use super::super::read_states;
use super::Scheduler;

const PASSWORD: &str = "schedule-test-password";
const TEST_DELAY: Duration = Duration::from_millis(50);
/// Long enough after the delay for a send that should not come.
const QUIET_AFTER: Duration = Duration::from_millis(400);

#[tokio::test(flavor = "multi_thread")]
async fn a_daemon_with_no_connection_sends_nothing_after_a_change() {
    let store = tempfile::tempdir().expect("a temp store");
    let checkout = tempfile::tempdir().expect("a temp checkout");
    let payload = json!({ "password": PASSWORD, "confirm": PASSWORD });
    let made = run(VaultVerb::Create, checkout.path(), store.path(), &payload);
    assert_eq!(made["status"], "ok", "{made}");
    super::super::set_vault_space(store.path(), true).expect("the switch is on");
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
