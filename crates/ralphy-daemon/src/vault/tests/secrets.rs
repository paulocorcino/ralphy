//! The vault secrets: the rules of secrets and fields on bodies in memory, and their verbs on a
//! temp checkout and a temp daemon store.

use serde_json::{json, Value};

use crate::vault::body::{Body, FieldKind, Secret};
use crate::vault::capture;
use crate::vault::keystore::KeyStore;
use crate::vault::secrets::{self, FieldInput, SecretError};
use crate::vault::{run, VaultVerb};

const TIME: &str = "2026-12-10T12:00:00Z";

/// A time `n` seconds after a fixed start, in RFC 3339.
fn at(n: u32) -> String {
    format!("2026-12-10T12:{:02}:{:02}Z", n / 60, n % 60)
}

fn hidden<'a>(name: &'a str, value: &'a str) -> FieldInput<'a> {
    FieldInput {
        name,
        kind: FieldKind::Hidden,
        env: None,
        value: Some(value),
    }
}

fn secret<'a>(body: &'a Body, name: &str) -> &'a Secret {
    body.secrets
        .iter()
        .find(|s| s.name == name)
        .unwrap_or_else(|| panic!("no secret {name}"))
}

/// A temp checkout with an open vault, and a temp daemon store.
struct Scene {
    checkout: tempfile::TempDir,
    store: tempfile::TempDir,
}

impl Scene {
    fn with_vault(password: &str) -> Scene {
        let scene = Scene {
            checkout: tempfile::tempdir().expect("a temp checkout"),
            store: tempfile::tempdir().expect("a temp store"),
        };
        let payload = json!({ "repo": "demo", "password": password, "confirm": password });
        assert_ok(&scene.run(VaultVerb::Create, &payload));
        scene
    }

    fn run(&self, verb: VaultVerb, payload: &Value) -> Value {
        run(verb, self.checkout.path(), self.store.path(), payload)
    }

    /// Saves the secret `api` with a text field `user` and a hidden field `value`.
    fn save_api(&self, hidden_value: &str) -> Value {
        let fields = json!([
            { "name": "user", "kind": "text", "env": "API_USER", "value": "ana" },
            { "name": "value", "kind": "hidden", "value": hidden_value },
        ]);
        let payload = json!({ "repo": "demo", "secret": "api", "fields": fields });
        self.run(VaultVerb::SecretSave, &payload)
    }
}

fn assert_ok(reply: &Value) {
    assert_eq!(reply["status"], "ok", "{reply}");
}

/// The reply equals the shared reply file the UI tests read, once the time of each value,
/// which is the time of the test run, is set to the file's time.
fn assert_shared(reply: &Value, fixture: &str) {
    let mut reply = reply.clone();
    let secrets = reply.get_mut("secrets").and_then(Value::as_array_mut);
    for secret in secrets.into_iter().flatten() {
        let fields = secret.get_mut("fields").and_then(Value::as_array_mut);
        for field in fields.into_iter().flatten() {
            let time = field.get_mut("time").expect("a field has a time");
            if let Some(text) = time.as_str() {
                text.parse::<jiff::Timestamp>().expect("an RFC 3339 time");
                *time = json!(TIME);
            }
        }
    }
    let shared: Value = serde_json::from_str(fixture).expect("the fixture is JSON");
    assert_eq!(reply, shared, "the reply differs from its shared fixture");
}

#[test]
fn a_new_secret_starts_with_one_hidden_field_named_value() {
    let made = secrets::new_secret("api");
    assert_eq!(made.name, "api");
    assert_eq!(made.fields.len(), 1);
    let field = made.fields.first().expect("one field");
    assert_eq!(field.name, "value");
    assert_eq!(field.kind, FieldKind::Hidden);
    assert_eq!(field.env, None);
    assert_eq!(field.values, Vec::new());

    let mut body = Body::default();
    secrets::save(&mut body, "api", &[], &at(1)).expect("saved");
    assert_eq!(secret(&body, "api"), &made);
}

#[test]
fn a_field_keeps_ten_earlier_values() {
    let mut body = Body::default();
    for n in 1..=12 {
        let value = format!("correct-horse-vault-ten-earlier-{n}");
        secrets::save(&mut body, "api", &[hidden("value", &value)], &at(n)).expect("saved");
    }
    let again = hidden("value", "correct-horse-vault-ten-earlier-12");
    secrets::save(&mut body, "api", &[again], &at(13)).expect("an equal value is saved");
    let field = secret(&body, "api").fields.first().expect("one field");
    assert_eq!(
        field.values.len(),
        11,
        "the current value and ten earlier ones"
    );
    let first = field.values.first().expect("the oldest value");
    assert_eq!(first.value, "correct-horse-vault-ten-earlier-2");
    let last = field.values.last().expect("the current value");
    assert_eq!(last.value, "correct-horse-vault-ten-earlier-12");
    assert_eq!(last.time, at(12), "an equal value adds no value");
}

#[test]
fn two_fields_of_one_secret_cannot_share_a_variable_name() {
    let mut body = Body::default();
    let user = FieldInput {
        name: "user",
        kind: FieldKind::Text,
        env: Some("API_LOGIN"),
        value: Some("ana"),
    };
    secrets::save(&mut body, "api", &[user], &at(1)).expect("saved");
    let before = body.clone();
    let token = FieldInput {
        name: "token",
        kind: FieldKind::Hidden,
        env: Some("api_login"),
        value: Some("correct-horse-vault-same-variable"),
    };
    let err = secrets::save(&mut body, "api", &[token], &at(2)).expect_err("refused");
    assert_eq!(
        err,
        SecretError::SameVariable {
            first: "user".to_owned(),
            second: "token".to_owned(),
        }
    );
    let text = err.to_string();
    assert!(text.contains("user") && text.contains("token"), "{text}");
    assert_eq!(body, before, "a refused save changes nothing");

    let other = FieldInput {
        env: Some("API_TOKEN"),
        ..token
    };
    secrets::save(&mut body, "api", &[other], &at(3)).expect("another name is saved");
}

#[test]
fn the_last_field_of_a_secret_is_not_removed() {
    let mut body = Body::default();
    let fields = [
        hidden("value", "correct-horse-vault-last-field"),
        hidden("pin", "1234"),
    ];
    secrets::save(&mut body, "api", &fields, &at(1)).expect("saved");
    secrets::remove_field(&mut body, "api", "pin").expect("one of two goes");
    let last = secrets::remove_field(&mut body, "api", "value");
    assert_eq!(last, Err(SecretError::LastField));
    assert_eq!(secret(&body, "api").fields.len(), 1);
    let none = secrets::remove_field(&mut body, "api", "pin");
    assert_eq!(none, Err(SecretError::NoField));
    secrets::remove_secret(&mut body, "api").expect("the secret goes");
    assert_eq!(body.secrets, Vec::new());
    assert_eq!(
        secrets::remove_secret(&mut body, "api"),
        Err(SecretError::NoSecret)
    );
}

#[test]
fn secrets_survive_a_daemon_restart() {
    const MARKER: &str = "correct-horse-vault-hidden-restart";
    let scene = Scene::with_vault("correct-horse-vault-secrets-restart");
    let saved = scene.save_api(MARKER);
    assert_ok(&saved);

    // A daemon that starts again has only its store and the vault file on the disk.
    let restarted = KeyStore::in_store(scene.store.path());
    let body = capture::read_open(scene.checkout.path(), &restarted).expect("the vault reads");
    let api = secret(&body, "api");
    let names: Vec<&str> = api.fields.iter().map(|f| f.name.as_str()).collect();
    assert_eq!(names, ["user", "value"]);
    let value = api
        .fields
        .iter()
        .find(|f| f.name == "value")
        .expect("the hidden field");
    assert_eq!(value.kind, FieldKind::Hidden);
    assert_eq!(value.values.last().map(|v| v.value.as_str()), Some(MARKER));
    let user = api
        .fields
        .iter()
        .find(|f| f.name == "user")
        .expect("the text field");
    assert_eq!(user.env.as_deref(), Some("API_USER"));

    let listed = scene.run(VaultVerb::Secrets, &json!({ "repo": "demo" }));
    let reread = &listed["secrets"];
    assert_eq!(
        reread, &saved["secrets"],
        "the reread lists what the save replied"
    );
}

#[test]
fn the_list_of_secrets_carries_no_hidden_value() {
    const MARKER: &str = "correct-horse-vault-hidden-list";
    let scene = Scene::with_vault("correct-horse-vault-secrets-list");
    assert_ok(&scene.save_api(MARKER));
    let listed = scene.run(VaultVerb::Secrets, &json!({ "repo": "demo" }));
    assert_ok(&listed);
    let text = listed.to_string();
    assert!(text.contains("\"api\"") && text.contains("ana"), "{text}");
    assert!(
        !text.contains(MARKER),
        "the list holds a hidden value: {text}"
    );
    assert_shared(
        &listed,
        include_str!("../../../ui-tests/fixtures/vault.secrets.json"),
    );

    let reveal = json!({ "repo": "demo", "secret": "api", "field": "value" });
    let revealed = scene.run(VaultVerb::Reveal, &reveal);
    assert_eq!(revealed["value"], MARKER, "{revealed}");
}

#[test]
fn the_secret_verbs_reply_their_shared_fixtures() {
    let scene = Scene::with_vault("correct-horse-vault-secrets-fixtures");
    assert_shared(
        &scene.save_api("correct-horse-vault-hidden-fixtures"),
        include_str!("../../../ui-tests/fixtures/vault.secret.save.json"),
    );
    let reveal = json!({ "repo": "demo", "secret": "api", "field": "value" });
    assert_shared(
        &scene.run(VaultVerb::Reveal, &reveal),
        include_str!("../../../ui-tests/fixtures/vault.reveal.json"),
    );
    let user = json!({ "repo": "demo", "secret": "api", "field": "user" });
    assert_shared(
        &scene.run(VaultVerb::FieldRemove, &user),
        include_str!("../../../ui-tests/fixtures/vault.field.remove.json"),
    );
    let api = json!({ "repo": "demo", "secret": "api" });
    assert_shared(
        &scene.run(VaultVerb::SecretRemove, &api),
        include_str!("../../../ui-tests/fixtures/vault.secret.remove.json"),
    );
    let again = scene.run(VaultVerb::SecretRemove, &api);
    assert_eq!(again["failure"]["code"], "vault-no-secret", "{again}");
}

#[test]
fn a_hidden_field_becomes_a_text_field_only_with_a_new_value() {
    const MARKER: &str = "correct-horse-vault-hidden-kind";
    let scene = Scene::with_vault("correct-horse-vault-secrets-kind");
    assert_ok(&scene.save_api(MARKER));
    let shown = json!([{ "name": "value", "kind": "text" }]);
    let payload = json!({ "repo": "demo", "secret": "api", "fields": shown });
    let refused = scene.run(VaultVerb::SecretSave, &payload);
    assert_eq!(
        refused["failure"]["code"], "vault-kind-needs-value",
        "{refused}"
    );
    assert!(!refused.to_string().contains(MARKER), "{refused}");
    let listed = scene.run(VaultVerb::Secrets, &json!({ "repo": "demo" }));
    assert!(!listed.to_string().contains(MARKER), "{listed}");
    let reveal = json!({ "repo": "demo", "secret": "api", "field": "value" });
    assert_eq!(scene.run(VaultVerb::Reveal, &reveal)["value"], MARKER);
}

#[test]
fn a_new_kind_drops_the_values_of_the_old_kind() {
    let mut body = Body::default();
    let user = FieldInput {
        name: "user",
        kind: FieldKind::Text,
        env: None,
        value: Some("ana"),
    };
    secrets::save(&mut body, "api", &[user], &at(1)).expect("saved");
    let hide = FieldInput {
        kind: FieldKind::Hidden,
        value: None,
        ..user
    };
    secrets::save(&mut body, "api", &[hide], &at(2)).expect("a text field becomes hidden");
    let field = secret(&body, "api").fields.first().expect("one field");
    assert_eq!(field.kind, FieldKind::Hidden);
    assert_eq!(
        field.values,
        Vec::new(),
        "the text value is not kept as hidden"
    );

    let pin = hidden("user", "correct-horse-vault-kind-hidden");
    secrets::save(&mut body, "api", &[pin], &at(3)).expect("saved");
    let show = FieldInput {
        value: Some("bob"),
        ..user
    };
    secrets::save(&mut body, "api", &[show], &at(4)).expect("a new value makes it text");
    let field = secret(&body, "api").fields.first().expect("one field");
    let values: Vec<&str> = field.values.iter().map(|v| v.value.as_str()).collect();
    assert_eq!(values, ["bob"], "the hidden value is not kept as text");
}

#[test]
fn a_hidden_field_saved_without_a_value_keeps_its_value() {
    const MARKER: &str = "correct-horse-vault-hidden-kept";
    let mut body = Body::default();
    secrets::save(&mut body, "api", &[hidden("value", MARKER)], &at(1)).expect("saved");
    let kept = FieldInput {
        name: "value",
        kind: FieldKind::Hidden,
        env: Some("API_TOKEN"),
        value: None,
    };
    secrets::save(&mut body, "api", &[kept], &at(2)).expect("saved");
    let revealed = secrets::reveal(&body, "api", "value").expect("the field");
    assert_eq!(revealed, Some(MARKER));
    let field = secret(&body, "api").fields.first().expect("one field");
    assert_eq!(field.env.as_deref(), Some("API_TOKEN"));
}

#[test]
fn a_secret_save_that_passes_twenty_mb_is_refused() {
    let scene = Scene::with_vault("correct-horse-vault-secrets-full");
    let large = "x".repeat(20 * 1024 * 1024 + 1);
    let fields = json!([{ "name": "value", "kind": "hidden", "value": large }]);
    let payload = json!({ "repo": "demo", "secret": "api", "fields": fields });
    let refused = scene.run(VaultVerb::SecretSave, &payload);
    assert_eq!(
        refused["failure"]["code"], "vault-is-full",
        "{}",
        refused["failure"]
    );
    let listed = scene.run(VaultVerb::Secrets, &json!({ "repo": "demo" }));
    assert_eq!(
        listed["secrets"],
        json!([]),
        "a refused save changes nothing"
    );
}
