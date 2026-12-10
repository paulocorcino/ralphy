//! The password check every 14 days and the password change, on a temp checkout and a temp
//! daemon store, with the clock given to each verb.

use serde_json::{json, Value};

use super::fixture_body;
use crate::attention::tick::vault_checks;
use crate::attention::{list, Kind, RunsRead};
use crate::vault::format::{self, VaultError};
use crate::vault::keystore::KeyStore;
use crate::vault::verbs::run_at;
use crate::vault::{refusal, VaultCaller, VaultVerb, FILE_NAME};
use crate::{registry, DaemonFailure};

/// The time a test answers at: far from the real clock, so only the given time can match.
fn t0() -> jiff::Timestamp {
    "2026-01-05T09:00:00Z".parse().expect("a time")
}

fn after(hours: i64) -> jiff::Timestamp {
    t0().checked_add(jiff::SignedDuration::from_hours(hours))
        .expect("a time")
}

/// A temp daemon store, with one registered checkout inside it, whose vault is open.
struct Scene {
    store: tempfile::TempDir,
}

impl Scene {
    /// The vault is made by the format with `body` and opened by the verb.
    fn open_with(password: &str, body: &crate::vault::body::Body) -> Scene {
        let scene = Scene {
            store: tempfile::tempdir().expect("a temp store"),
        };
        std::fs::create_dir(scene.checkout()).expect("the checkout folder");
        let created = format::create(password, body).expect("the vault is made");
        std::fs::write(scene.vault(), created.bytes).expect("the vault is written");
        let opened = scene.run(VaultVerb::Open, &json!({ "password": password }), t0());
        assert_eq!(opened["status"], "ok", "{opened}");
        scene
    }

    fn open(password: &str) -> Scene {
        Scene::open_with(password, &crate::vault::body::Body::default())
    }

    fn checkout(&self) -> std::path::PathBuf {
        self.store.path().join("checkout")
    }

    fn vault(&self) -> std::path::PathBuf {
        self.checkout().join(FILE_NAME)
    }

    fn run(&self, verb: VaultVerb, payload: &Value, now: jiff::Timestamp) -> Value {
        run_at(verb, &self.checkout(), self.store.path(), payload, now)
    }

    fn last_check(&self) -> jiff::Timestamp {
        let open = KeyStore::in_store(self.store.path())
            .open_vaults()
            .expect("the key store reads");
        assert_eq!(open.len(), 1, "{open:?}");
        open[0].last_check
    }

    fn state(&self) -> Value {
        self.run(VaultVerb::State, &json!({}), t0())
    }
}

fn check(password: &str) -> Value {
    json!({ "repo": "owner/vault", "password": password })
}

fn change(password: &str, confirm: &str) -> Value {
    json!({ "repo": "owner/vault", "password": password, "confirm": confirm })
}

/// The reply equals the shared reply file the UI tests read (`ui-tests/fixtures/`).
fn assert_shared(reply: &Value, fixture: &str) {
    let shared: Value = serde_json::from_str(fixture).expect("the fixture is JSON");
    assert_eq!(reply, &shared, "the reply differs from its shared fixture");
}

#[test]
fn the_reminder_shows_after_14_days_and_not_before() {
    let scene = Scene::open("correct-horse-vault-v5-reminder");
    let mut repos = registry::RegistryStore::default();
    repos.upsert("owner/vault", &scene.checkout().to_string_lossy());
    let opened = scene.last_check();
    let at = |hours| {
        opened
            .checked_add(jiff::SignedDuration::from_hours(hours))
            .expect("a time")
    };
    let items = |now| {
        let runs = RunsRead {
            vaults: vault_checks(&repos, scene.store.path(), now),
            ..RunsRead::default()
        };
        list(&[], &runs, &|_| false)
    };
    assert_eq!(
        items(at(14 * 24 - 1)),
        [],
        "13 days and 23 hours is not due"
    );
    let due = items(at(14 * 24));
    assert_eq!(due.len(), 1, "{due:?}");
    assert_eq!(due[0].kind, Kind::VaultPasswordCheck);
    assert_eq!(due[0].repo.as_deref(), Some("owner/vault"));
    assert!(!due[0].dismissable, "the check stays until it is answered");
    let wire = serde_json::to_value(&due[0]).expect("a request serializes");
    assert_eq!(wire["kind"], "vault-password-check");
}

#[test]
fn a_right_answer_resets_the_date() {
    let password = "correct-horse-vault-v5-right";
    let scene = Scene::open(password);
    let now = after(15 * 24);
    let reply = scene.run(VaultVerb::Check, &check(password), now);
    assert_shared(
        &reply,
        include_str!("../../../ui-tests/fixtures/vault.check.json"),
    );
    assert_eq!(scene.last_check(), now);
}

#[test]
fn a_wrong_answer_warns_and_keeps_the_vault_open() {
    let scene = Scene::open("correct-horse-vault-v5-wrong-a");
    let before = scene.last_check();
    let reply = scene.run(
        VaultVerb::Check,
        &check("correct-horse-vault-v5-wrong-b"),
        after(15 * 24),
    );
    assert_shared(
        &reply,
        include_str!("../../../ui-tests/fixtures/vault.check--wrong.json"),
    );
    assert_eq!(scene.state()["state"], "open");
    assert_eq!(
        scene.last_check(),
        before,
        "a wrong answer does not reset the date"
    );
}

#[test]
fn after_a_password_change_the_old_password_fails_and_the_new_one_opens() {
    let old = "correct-horse-vault-v5-change-old";
    let new = "correct-horse-vault-v5-change-new";
    let scene = Scene::open(old);
    let now = after(3);
    let reply = scene.run(VaultVerb::Password, &change(new, new), now);
    assert_shared(
        &reply,
        include_str!("../../../ui-tests/fixtures/vault.password.json"),
    );
    let bytes = std::fs::read(scene.vault()).expect("the vault reads");
    let err = format::open(&bytes, old).expect_err("the old password must fail");
    assert!(matches!(err, VaultError::WrongPassword), "{err:?}");
    format::open(&bytes, new).expect("the new password opens the vault");
    assert_eq!(scene.state()["state"], "open");
    assert_eq!(
        scene.last_check(),
        now,
        "a new password is a password just given"
    );
    let names: Vec<_> = std::fs::read_dir(scene.checkout())
        .expect("the checkout lists")
        .map(|e| e.expect("an entry").file_name())
        .collect();
    assert_eq!(names, [FILE_NAME], "no temporary file is left");
}

#[test]
fn a_password_change_keeps_every_entry_and_secret() {
    let old = "correct-horse-vault-v5-keep-old";
    let new = "correct-horse-vault-v5-keep-new";
    let body = fixture_body();
    let scene = Scene::open_with(old, &body);
    let reply = scene.run(VaultVerb::Password, &change(new, new), after(1));
    assert_eq!(reply["status"], "ok", "{reply}");
    let bytes = std::fs::read(scene.vault()).expect("the vault reads");
    assert_eq!(format::open(&bytes, new).expect("open").body, body);
}

#[test]
fn a_new_password_under_15_characters_is_refused() {
    let scene = Scene::open("correct-horse-vault-v5-short");
    let before = std::fs::read(scene.vault()).expect("the vault reads");
    let fourteen = "fourteen-chars";
    assert_eq!(fourteen.chars().count(), 14);
    let reply = scene.run(VaultVerb::Password, &change(fourteen, fourteen), after(1));
    assert_eq!(reply["status"], "error", "{reply}");
    assert_eq!(
        reply["failure"]["code"], "vault-password-too-short",
        "{reply}"
    );
    assert!(!reply.to_string().contains(fourteen), "{reply}");
    assert_eq!(
        std::fs::read(scene.vault()).expect("the vault reads"),
        before
    );
}

#[test]
fn password_verbs_are_refused_on_a_forwarded_request() {
    let mut headers = axum::http::HeaderMap::new();
    headers.insert("host", "127.0.0.1".parse().expect("a header"));
    let local = crate::routes::request_may_carry_a_secret(&headers);
    headers.insert("x-forwarded-for", "203.0.113.9".parse().expect("a header"));
    let forwarded = crate::routes::request_may_carry_a_secret(&headers);
    for verb in [VaultVerb::Check, VaultVerb::Password] {
        assert_eq!(
            refusal(verb, VaultCaller::Operator, local),
            None,
            "{verb:?}"
        );
        assert_eq!(
            refusal(verb, VaultCaller::Operator, forwarded),
            Some(DaemonFailure::VaultPasswordInClear),
            "{verb:?}"
        );
    }
}

#[test]
fn a_password_change_during_a_body_write_keeps_the_write_and_the_new_password() {
    let old = "correct-horse-vault-v5-race-old";
    let new = "correct-horse-vault-v5-race-new";
    let scene = std::sync::Arc::new(Scene::open(old));
    let keys = KeyStore::in_store(scene.store.path());
    let (done, finished) = std::sync::mpsc::channel();
    let mut changer = None;
    let written = crate::vault::capture::change(&scene.checkout(), &keys, |body| {
        let scene = std::sync::Arc::clone(&scene);
        changer = Some(std::thread::spawn(move || {
            let reply = scene.run(VaultVerb::Password, &change(new, new), after(1));
            done.send(()).expect("the test waits");
            reply
        }));
        // The change waits for this write; without the lock it ends well before the wait.
        let waited = finished.recv_timeout(std::time::Duration::from_secs(3));
        body.secrets.push(crate::vault::body::Secret {
            name: "written".to_owned(),
            ..Default::default()
        });
        waited.is_err()
    });
    let reply = changer.expect("spawned").join().expect("the change ends");
    assert_eq!(reply["status"], "ok", "{reply}");
    let (_, waited) = written
        .map_err(|e| format!("{e:?}"))
        .expect("the body write holds");
    assert!(
        waited,
        "the password change did not wait for the body write"
    );
    let bytes = std::fs::read(scene.vault()).expect("the vault reads");
    let opened = format::open(&bytes, new).expect("the new password opens the vault");
    let names: Vec<_> = opened.body.secrets.iter().map(|s| &s.name).collect();
    assert_eq!(names, ["written"]);
}
