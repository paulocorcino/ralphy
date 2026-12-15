//! Two daemons are two daemon stores, with two hosts, over one in-memory storage provider.

use std::path::Path;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::Mutex;

use ralphy_cloud_storage::{
    CloudStorage, Connection, InMemory, Key, Meta, Object, Space, StorageError,
};
use serde_json::{json, Value};

use super::super::super::access::{refusal, VaultCaller};
use super::super::super::verbs::{run_at, run_with_cloud, VaultVerb};
use super::super::super::FILE_NAME;
use super::super::{send, Problem, STATE_FILE};
use crate::attention::{cloud, AttentionRequest, Kind};
use crate::DaemonFailure;

const PASSWORD: &str = "cloud-history-test-password";
const HOST_A: &str = "Host-A";
const HOST_B: &str = "Host-B";

/// A connected in-memory provider that records each key it deletes, and refuses deletes
/// while `refuse_deletes` is set.
#[derive(Debug, Default)]
struct Recording {
    inner: InMemory,
    deleted: Mutex<Vec<String>>,
    refuse_deletes: AtomicBool,
}

impl Recording {
    fn connected() -> Recording {
        let storage = Recording::default();
        storage
            .inner
            .connect()
            .expect("the in-memory adapter connects");
        storage
    }

    fn deleted(&self) -> Vec<String> {
        let deleted = self.deleted.lock().expect("the delete record");
        deleted.iter().map(|k| name_of(k).to_owned()).collect()
    }
}

impl CloudStorage for Recording {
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
        if self.refuse_deletes.load(Ordering::SeqCst) {
            return Err(StorageError::Unreachable("deletes are off".to_owned()));
        }
        self.inner.delete(s, k)?;
        let mut deleted = self.deleted.lock().expect("the delete record");
        deleted.push(k.as_str().to_owned());
        Ok(())
    }
}

/// One daemon: its daemon store, its checkout, and its host name.
struct Daemon {
    store: tempfile::TempDir,
    checkout: tempfile::TempDir,
    host: &'static str,
}

impl Daemon {
    /// A daemon with a new vault.
    fn new(host: &'static str) -> Daemon {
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
        Daemon {
            store,
            checkout,
            host,
        }
    }

    /// A second daemon on `host` that holds the same vault and the same last version.
    fn twin(&self, host: &'static str) -> Daemon {
        let store = tempfile::tempdir().expect("a temp store");
        let checkout = tempfile::tempdir().expect("a temp checkout");
        let copy = |from: &Path, to: &Path| {
            std::fs::copy(from, to).expect("a copy for the twin daemon");
        };
        copy(
            &self.checkout.path().join(FILE_NAME),
            &checkout.path().join(FILE_NAME),
        );
        copy(
            &self.store.path().join(STATE_FILE),
            &store.path().join(STATE_FILE),
        );
        Daemon {
            store,
            checkout,
            host,
        }
    }

    fn send(&self, storage: &Recording, time: &str) -> String {
        let before = names(storage, &self.id());
        let now: jiff::Timestamp = time.parse().expect("a test time");
        send(
            storage,
            self.checkout.path(),
            self.store.path(),
            self.host,
            now,
        )
        .expect("a send");
        let after = names(storage, &self.id());
        let new: Vec<String> = after.into_iter().filter(|n| !before.contains(n)).collect();
        assert_eq!(new.len(), 1, "one new version per send: {new:?}");
        new[0].clone()
    }

    fn id(&self) -> String {
        let bytes = std::fs::read(self.checkout.path().join(FILE_NAME)).expect("the vault file");
        let id = super::super::format::vault_id(&bytes).expect("a vault header");
        id.expect("a version 2 vault").to_string()
    }

    fn run(&self, storage: &Recording, verb: VaultVerb, payload: &Value) -> Value {
        let storage: &dyn CloudStorage = storage;
        run_with_cloud(
            verb,
            self.checkout.path(),
            self.store.path(),
            payload,
            Some(storage),
        )
    }

    fn cloud(&self, storage: &Recording) -> Value {
        let reply = self.run(storage, VaultVerb::State, &json!({}));
        assert_eq!(reply["status"], "ok", "{reply}");
        reply["cloud"].clone()
    }

    fn pick(&self, storage: &Recording, version: &str) -> Value {
        self.run(
            storage,
            VaultVerb::CloudPick,
            &json!({ "version": version }),
        )
    }
}

fn name_of(key: &str) -> &str {
    key.rsplit('/').next().unwrap_or_default()
}

/// The names of the versions of the cloud copy of `id`, oldest first.
fn names(storage: &Recording, id: &str) -> Vec<String> {
    let space = Space::new("vaults").expect("the vaults space");
    let listed = storage
        .list(&space, &format!("{id}/versions/"))
        .expect("a list");
    listed
        .iter()
        .map(|o| name_of(o.key.as_str()).to_owned())
        .collect()
}

fn has_meta(storage: &Recording, id: &str) -> bool {
    let space = Space::new("vaults").expect("the vaults space");
    let key = Key::new(&format!("{id}/meta.json")).expect("the meta key");
    matches!(storage.stat(&space, &key), Ok(Some(_)))
}

fn hour(h: u8) -> String {
    format!("2026-12-13T{h:02}:00:00Z")
}

/// The versions and hosts of the `conflict` field of a `cloud` object.
fn conflict(cloud: &Value) -> Vec<(String, String)> {
    let heads = cloud["conflict"].as_array().expect("a conflict array");
    heads
        .iter()
        .map(|h| {
            let text = |field: &str| h[field].as_str().expect("a text field").to_owned();
            assert!(text("created").parse::<jiff::Timestamp>().is_ok(), "{h}");
            (text("version"), text("host"))
        })
        .collect()
}

/// The conflict request of the vault `id`, if its cloud copy is in conflict.
fn conflict_request(id: &str) -> Option<AttentionRequest> {
    let problems = crate::vault::send_problems(Path::new("no-store"), Path::new("no-registry"));
    let mine = problems
        .into_iter()
        .filter(|p| p.vault_id == id && p.problem == Problem::Conflict)
        .collect();
    let located = cloud::located(&Vec::new(), mine);
    located.first().map(cloud::request)
}

/// Daemon A sends a first version, daemon B starts from it, then each sends one version.
fn forked(storage: &Recording) -> (Daemon, Daemon, String, String, String) {
    let a = Daemon::new(HOST_A);
    let first = a.send(storage, &hour(10));
    let b = a.twin(HOST_B);
    let from_a = a.send(storage, &hour(11));
    let from_b = b.send(storage, &hour(12));
    (a, b, first, from_a, from_b)
}

#[test]
fn seven_sends_keep_the_five_newest_versions() {
    let storage = Recording::connected();
    let a = Daemon::new(HOST_A);
    let sent: Vec<String> = (10..17).map(|h| a.send(&storage, &hour(h))).collect();

    assert_eq!(names(&storage, &a.id()), sent[2..].to_vec());
    assert!(has_meta(&storage, &a.id()));
    assert_eq!(storage.deleted(), sent[..2].to_vec());
    assert_eq!(a.cloud(&storage)["conflict"], json!([]));
}

#[test]
fn two_daemons_from_one_parent_make_a_conflict() {
    let storage = Recording::connected();
    let a = Daemon::new(HOST_A);
    let first = a.send(&storage, &hour(10));
    assert_eq!(a.cloud(&storage)["conflict"], json!([]));
    let b = a.twin(HOST_B);
    let from_a = a.send(&storage, &hour(11));
    let from_b = b.send(&storage, &hour(12));

    assert_eq!(
        names(&storage, &a.id()),
        [first, from_a.clone(), from_b.clone()]
    );
    let expected = vec![(from_a, "host-a".to_owned()), (from_b, "host-b".to_owned())];
    assert_eq!(conflict(&a.cloud(&storage)), expected);
    assert_eq!(conflict(&b.cloud(&storage)), expected);
    assert_eq!(storage.deleted(), Vec::<String>::new());
}

#[test]
fn picking_a_version_deletes_only_the_losing_head() {
    let storage = Recording::connected();
    let (a, _b, first, from_a, from_b) = forked(&storage);
    let request = conflict_request(&a.id()).expect("a conflict request");
    assert_eq!(request.kind, Kind::CloudConflict);
    assert!(!request.dismissable);
    let detail = request.detail.unwrap_or_default();
    assert!(
        detail.contains("host-a") && detail.contains("host-b"),
        "{detail}"
    );

    let picked = a.pick(&storage, &from_a);
    assert_eq!(picked["status"], "ok", "{picked}");
    assert_eq!(picked["cloud"]["conflict"], json!([]), "{picked}");
    assert_eq!(storage.deleted(), [from_b]);
    assert_eq!(names(&storage, &a.id()), [first, from_a]);
    assert!(conflict_request(&a.id()).is_none());
    assert_eq!(a.cloud(&storage)["conflict"], json!([]));
}

#[test]
fn ralphy_deletes_nothing_else_in_the_provider() {
    let storage = Recording::connected();
    let a = Daemon::new(HOST_A);
    let mut from_a: Vec<String> = (10..13).map(|h| a.send(&storage, &hour(h))).collect();
    let b = a.twin(HOST_B);
    from_a.extend((13..17).map(|h| a.send(&storage, &hour(h))));
    let from_b = b.send(&storage, &hour(20));
    let picked = a.pick(&storage, &from_a[6]);
    assert_eq!(picked["status"], "ok", "{picked}");

    let past_the_five = from_a[..3].to_vec();
    let mut expected = past_the_five;
    expected.push(from_b);
    assert_eq!(storage.deleted(), expected);
    assert_eq!(names(&storage, &a.id()), from_a[3..].to_vec());
    assert!(has_meta(&storage, &a.id()));
}

#[test]
fn a_pick_of_a_non_head_is_refused() {
    let storage = Recording::connected();
    let (a, _b, first, from_a, from_b) = forked(&storage);

    for version in [first.as_str(), "20261213T000000Z-host-a-00000000.vault"] {
        let refused = a.pick(&storage, version);
        assert_ne!(refused["status"], "ok", "{refused}");
    }
    assert_eq!(storage.deleted(), Vec::<String>::new());
    assert_eq!(names(&storage, &a.id()), [first, from_a, from_b]);
    assert!(conflict_request(&a.id()).is_some());
}

#[test]
fn a_failed_rotation_is_tried_again() {
    let storage = Recording::connected();
    let a = Daemon::new(HOST_A);
    storage.refuse_deletes.store(true, Ordering::SeqCst);
    let mut sent: Vec<String> = (10..16).map(|h| a.send(&storage, &hour(h))).collect();
    assert_eq!(a.cloud(&storage)["state"], "sent");
    assert_eq!(names(&storage, &a.id()), sent);

    storage.refuse_deletes.store(false, Ordering::SeqCst);
    sent.push(a.send(&storage, &hour(16)));
    assert_eq!(a.cloud(&storage)["state"], "sent");
    assert_eq!(names(&storage, &a.id()), sent[2..].to_vec());
    assert_eq!(storage.deleted(), sent[..2].to_vec());
}

#[test]
fn a_bearer_cannot_pick_a_version() {
    let refused = refusal(VaultVerb::CloudPick, VaultCaller::Bearer, true);
    assert_eq!(refused, Some(DaemonFailure::VaultOperatorOnly));
}

/// The meta field `field` of the version `name` of the cloud copy of `id`.
fn meta_of(storage: &Recording, id: &str, name: &str, field: &str) -> String {
    let space = Space::new("vaults").expect("the vaults space");
    let listed = storage
        .list(&space, &format!("{id}/versions/"))
        .expect("a list");
    let version = listed
        .into_iter()
        .find(|o| name_of(o.key.as_str()) == name)
        .expect("the version is listed");
    version.meta.get(field).unwrap_or_default().to_owned()
}

#[test]
fn the_rotation_never_deletes_a_head() {
    let storage = Recording::connected();
    let a = Daemon::new(HOST_A);
    let first = a.send(&storage, &hour(10));
    let b = a.twin(HOST_B);
    let from_b = b.send(&storage, &hour(11));
    let from_a: Vec<String> = (12..18).map(|h| a.send(&storage, &hour(h))).collect();

    assert!(names(&storage, &a.id()).contains(&from_b));
    assert_eq!(storage.deleted(), [first, from_a[0].clone()]);
}

#[test]
fn the_picked_head_is_the_parent_of_the_next_send() {
    let storage = Recording::connected();
    let (a, _b, _first, _from_a, from_b) = forked(&storage);
    let picked = a.pick(&storage, &from_b);
    assert_eq!(picked["status"], "ok", "{picked}");

    let next = a.send(&storage, &hour(13));
    assert_eq!(meta_of(&storage, &a.id(), &next, "parent"), from_b);
}
