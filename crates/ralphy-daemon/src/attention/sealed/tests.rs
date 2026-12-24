use serde_json::json;

use super::*;
use crate::attention::{list, RunsRead};
use crate::sealed::{self, Closed, Secret, KEPT};

/// A store whose daemon token is sealed and whose store key is gone.
fn store_with_a_lost_store_key() -> tempfile::TempDir {
    let store = tempfile::tempdir().expect("scratch store");
    std::fs::write(
        Secret::DaemonToken.path_in(store.path()),
        b"RALPHY-SEALED 1\n",
    )
    .expect("a sealed file");
    store
}

fn requests_of(store: &std::path::Path) -> Vec<AttentionRequest> {
    let runs = RunsRead {
        sealed: KEPT.closed_in(store),
        ..RunsRead::default()
    };
    list(&[], &runs, &|_| false)
}

#[test]
fn a_secret_that_does_not_open_asks_once() {
    let store = store_with_a_lost_store_key();
    for _ in 0..3 {
        sealed::open_sealed(store.path(), &Secret::DaemonToken).expect_err("it does not open");
    }
    let asked = requests_of(store.path());
    let [request] = asked.as_slice() else {
        panic!("one request, not {asked:?}");
    };
    assert_eq!(request.kind, Kind::SecretClosed);
    assert_eq!(request.id, "secret:daemon-token");
    assert!(!request.dismissable, "it lasts while the failure lasts");
    let detail = request.detail.as_deref().expect("a detail");
    assert!(detail.contains("daemon token"), "the secret: {detail}");
    assert!(
        detail.contains("the store key is missing"),
        "the reason: {detail}"
    );
    assert!(
        detail.contains("delete the file daemon-token"),
        "the action: {detail}"
    );
}

#[test]
fn a_repaired_secret_ends_its_request() {
    let store = store_with_a_lost_store_key();
    sealed::open_sealed(store.path(), &Secret::DaemonToken).expect_err("it does not open");
    assert_eq!(requests_of(store.path()).len(), 1);
    std::fs::remove_file(Secret::DaemonToken.path_in(store.path())).expect("the operator's fix");
    assert!(sealed::open_sealed(store.path(), &Secret::DaemonToken).is_ok());
    assert_eq!(requests_of(store.path()).len(), 0);
}

#[test]
fn the_start_lists_every_secret_that_does_not_open() {
    let store = store_with_a_lost_store_key();
    let first = sealed::first_sealing(store.path());
    sealed::keep_standing(store.path(), &first);
    let keys: Vec<String> = KEPT
        .closed_in(store.path())
        .iter()
        .map(Closed::key)
        .collect();
    assert_eq!(keys, ["daemon-token"]);
    assert_eq!(
        KEPT.level_in(store.path()),
        sealed::protection_level(store.path()).expect("a header"),
        "the level that the header names"
    );
}

#[test]
fn the_attention_reply_of_a_closed_secret_keeps_its_fields() {
    let store = store_with_a_lost_store_key();
    sealed::open_sealed(store.path(), &Secret::DaemonToken).expect_err("it does not open");
    let reply = json!({ "requests": requests_of(store.path()) });
    crate::tests::golden::check(
        "api-attention--secret-closed",
        reply,
        &["/requests/0/since"],
    );
}
