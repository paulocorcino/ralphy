//! The verbs of the CLI on a temp checkout registered in a temp daemon store: the bearer scope,
//! the variables of `vault.env`, the checkout of a folder and the record of uses.

use std::path::{Path, PathBuf};

use serde_json::{json, Value};

use crate::dispatch::Verb;
use crate::vault::keystore::KeyStore;
use crate::vault::uses::RECORD_LIMIT;
use crate::vault::{refusal, run, run_for_the_cli, VaultCaller, VaultVerb};
use crate::{owner_only, registry, DaemonFailure};

const TIME: &str = "2026-12-10T12:00:00Z";

/// A temp checkout registered as `owner/demo` in a temp daemon store, with an open vault.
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
        let mut repos = registry::RegistryStore::default();
        repos.upsert("owner/demo", &scene.checkout.path().to_string_lossy());
        registry::save_to(&repos, &scene.registry()).expect("the registry");
        std::fs::create_dir(scene.folder()).expect("a folder of the checkout");
        let payload = json!({ "repo": "owner/demo", "password": password, "confirm": password });
        assert_ok(&scene.operator(VaultVerb::Create, &payload));
        scene
    }

    fn registry(&self) -> PathBuf {
        self.store.path().join("repos.toml")
    }

    /// A folder inside the checkout, where the CLI runs.
    fn folder(&self) -> PathBuf {
        self.checkout.path().join("src")
    }

    fn operator(&self, verb: VaultVerb, payload: &Value) -> Value {
        run(verb, self.checkout.path(), self.store.path(), payload)
    }

    /// Sends `verb` as the CLI does: from `cwd`, with no `repo`.
    fn cli_from(&self, cwd: &Path, verb: VaultVerb, payload: &Value) -> Value {
        let mut payload = payload.clone();
        payload["cwd"] = json!(cwd.to_string_lossy());
        run_for_the_cli(verb, &self.registry(), self.store.path(), &payload)
    }

    fn cli(&self, verb: VaultVerb, payload: &Value) -> Value {
        self.cli_from(&self.folder(), verb, payload)
    }

    fn save(&self, secret: &str, fields: &Value) {
        let payload = json!({ "repo": "owner/demo", "secret": secret, "fields": fields });
        assert_ok(&self.operator(VaultVerb::SecretSave, &payload));
    }

    /// The secret `api`: a text field `user` named `API_USER`, and a hidden field `value`.
    fn save_api(&self, hidden_value: &str) {
        let fields = json!([
            { "name": "user", "kind": "text", "env": "API_USER", "value": "ana" },
            { "name": "value", "kind": "hidden", "value": hidden_value },
        ]);
        self.save("api", &fields);
    }

    fn uses_path(&self) -> PathBuf {
        let keys = KeyStore::in_store(self.store.path());
        keys.uses_path(self.checkout.path())
            .expect("the record of uses has a path")
    }
}

fn assert_ok(reply: &Value) {
    assert_eq!(reply["status"], "ok", "{reply}");
}

fn assert_code(reply: &Value, code: &str) {
    assert_eq!(reply["status"], "error", "{reply}");
    assert_eq!(reply["failure"]["code"], code, "{reply}");
}

/// The variables of a `vault.env` reply, by name.
fn variables(reply: &Value) -> Vec<(String, String)> {
    let list = reply["env"].as_array().expect("a list of variables");
    list.iter()
        .map(|v| {
            let name = v["name"].as_str().expect("a name");
            (
                name.to_owned(),
                v["value"].as_str().unwrap_or("").to_owned(),
            )
        })
        .collect()
}

fn env_of(secrets: &[&str]) -> Value {
    json!({ "secrets": secrets, "program": "node", "args": ["build.js"] })
}

/// One payload for each verb of the CLI, on the secret `api` and the file `app.env`.
fn cli_payloads() -> [(VaultVerb, Value); 5] {
    [
        (VaultVerb::List, json!({})),
        (VaultVerb::Show, json!({ "secret": "api" })),
        (VaultVerb::Env, env_of(&["api"])),
        (
            VaultVerb::Set,
            json!({ "secret": "api", "field": "user", "value": "bea" }),
        ),
        (VaultVerb::Add, json!({ "path": "app.env" })),
    ]
}

#[test]
fn a_bearer_caller_reaches_the_cli_verbs_only() {
    let scene = Scene::with_vault("correct-horse-vault-cli-c11");
    scene.save_api("correct-horse-vault-hidden-cli-c11");
    std::fs::write(scene.checkout.path().join("app.env"), "A=1").expect("the file");
    // The vault verb `restore` is not in this tree; the loop below covers it once it is.
    let refused = [VaultVerb::Remove, VaultVerb::Reveal, VaultVerb::Open];
    for (verb, payload) in cli_payloads() {
        assert_eq!(refusal(verb, VaultCaller::Bearer, true), None, "{verb:?}");
        assert_ok(&scene.cli(verb, &payload));
    }
    for verb in refused {
        let found = refusal(verb, VaultCaller::Bearer, true);
        assert_eq!(found, Some(DaemonFailure::VaultOperatorOnly), "{verb:?}");
    }
    let cli: Vec<VaultVerb> = cli_payloads().iter().map(|(v, _)| *v).collect();
    for verb in Verb::ALL.iter().filter_map(|v| VaultVerb::of(*v)) {
        let found = refusal(verb, VaultCaller::Bearer, true);
        let expected = (!cli.contains(&verb)).then_some(DaemonFailure::VaultOperatorOnly);
        assert_eq!(found, expected, "{verb:?}");
    }
}

#[test]
fn list_and_show_never_carry_a_hidden_value() {
    const MARKER: &str = "correct-horse-vault-hidden-cli-c12";
    let scene = Scene::with_vault("correct-horse-vault-cli-c12");
    scene.save_api(MARKER);
    let listed = scene.cli(VaultVerb::List, &json!({}));
    assert_ok(&listed);
    assert_eq!(listed["secrets"][0]["fields"][1]["variable"], "API_VALUE");
    let shown = scene.cli(VaultVerb::Show, &json!({ "secret": "api" }));
    assert_eq!(shown["secret"]["fields"][0]["value"], "ana", "{shown}");
    for reply in [listed, shown] {
        assert!(!reply.to_string().contains(MARKER), "{reply}");
    }
}

#[test]
fn env_names_follow_secret_underscore_field_in_upper_case() {
    let scene = Scene::with_vault("correct-horse-vault-cli-c13");
    let value = "correct-horse-vault-hidden-cli-c13";
    let fields = json!([{ "name": "token", "kind": "hidden", "value": value }]);
    scene.save("my-api", &fields);
    let reply = scene.cli(VaultVerb::Env, &env_of(&["my-api"]));
    assert_ok(&reply);
    assert_eq!(
        variables(&reply),
        [("MY_API_TOKEN".to_owned(), value.to_owned())]
    );
    assert_eq!(reply["env"][0]["hidden"], true, "{reply}");
}

#[test]
fn a_field_s_own_variable_name_wins() {
    let scene = Scene::with_vault("correct-horse-vault-cli-c14");
    let value = "correct-horse-vault-hidden-cli-c14";
    let field = json!({ "name": "token", "kind": "hidden", "env": "GITHUB_TOKEN", "value": value });
    scene.save("gh", &json!([field]));
    let reply = scene.cli(VaultVerb::Env, &env_of(&["gh"]));
    assert_eq!(
        variables(&reply),
        [("GITHUB_TOKEN".to_owned(), value.to_owned())]
    );
}

#[test]
fn two_fields_with_one_variable_name_fail_naming_both() {
    const FIRST: &str = "correct-horse-vault-hidden-cli-c15-first";
    const SECOND: &str = "correct-horse-vault-hidden-cli-c15-second";
    let scene = Scene::with_vault("correct-horse-vault-cli-c15");
    // Both give MY_API_TOKEN.
    scene.save(
        "my.api",
        &json!([{ "name": "token", "kind": "hidden", "value": FIRST }]),
    );
    scene.save(
        "my_api",
        &json!([{ "name": "token", "kind": "hidden", "value": SECOND }]),
    );
    let reply = scene.cli(VaultVerb::Env, &env_of(&["my.api", "my_api"]));
    assert_code(&reply, "vault-same-variable");
    let details = &reply["failure"]["details"];
    assert_eq!(details["first"], "my.api.token", "{reply}");
    assert_eq!(details["second"], "my_api.token", "{reply}");
    let text = reply.to_string();
    assert!(!text.contains(FIRST) && !text.contains(SECOND), "{reply}");
    assert!(!scene.uses_path().exists(), "a refused run is not a use");
}

#[test]
fn each_env_and_set_is_recorded_without_the_environment() {
    const HIDDEN: &str = "correct-horse-vault-hidden-cli-c16";
    const NEW: &str = "correct-horse-vault-hidden-cli-c16-new";
    let scene = Scene::with_vault("correct-horse-vault-cli-c16");
    scene.save_api(HIDDEN);
    let run = json!({
        "secrets": ["api"],
        "program": "node",
        "args": ["build.js", "--fast"],
        "origin": "console-7",
    });
    assert_ok(&scene.cli(VaultVerb::Env, &run));
    let set = json!({ "secret": "api", "field": "value", "value": NEW });
    assert_ok(&scene.cli(VaultVerb::Set, &set));

    let path = scene.uses_path();
    let text = std::fs::read_to_string(&path).expect("the record of uses");
    for leak in [HIDDEN, NEW, "API_VALUE", "API_USER", "ana"] {
        assert!(!text.contains(leak), "the record holds {leak}: {text}");
    }
    let lines: Vec<Value> = text
        .lines()
        .map(|l| serde_json::from_str(l).expect("a JSON line"))
        .collect();
    assert_eq!(lines.len(), 2, "{text}");
    for line in &lines {
        let mut keys: Vec<&String> = line.as_object().expect("an object").keys().collect();
        keys.sort();
        assert_eq!(
            keys,
            ["args", "origin", "program", "secret", "time", "verb"]
        );
        let time = line["time"].as_str().expect("a time");
        time.parse::<jiff::Timestamp>().expect("an RFC 3339 time");
    }
    let run_line = &lines[0];
    assert_eq!(run_line["verb"], "run");
    assert_eq!(run_line["secret"], "api");
    assert_eq!(run_line["program"], "node");
    assert_eq!(run_line["args"], json!(["build.js", "--fast"]));
    assert_eq!(run_line["origin"], "console-7");
    assert_eq!(lines[1]["verb"], "set");
    assert_eq!(lines[1]["origin"], "terminal");
    assert!(owner_only::is_owner_only(&path).expect("the protection reads"));
}

#[test]
fn a_run_whose_use_cannot_be_recorded_gets_no_value() {
    const HIDDEN: &str = "correct-horse-vault-hidden-cli-c19";
    let scene = Scene::with_vault("correct-horse-vault-cli-c19");
    scene.save_api(HIDDEN);
    // A folder where the record's file goes: the append fails.
    std::fs::create_dir_all(scene.uses_path()).expect("a folder in the record's place");
    let reply = scene.cli(VaultVerb::Env, &env_of(&["api"]));
    assert_code(&reply, "vault-step-failed");
    assert!(reply.get("env").is_none(), "{reply}");
    assert!(!reply.to_string().contains(HIDDEN), "{reply}");
}

#[test]
fn a_long_program_and_long_arguments_are_cut_in_the_record() {
    let scene = Scene::with_vault("correct-horse-vault-cli-c29");
    scene.save_api("correct-horse-vault-hidden-cli-c29");
    let program = "p".repeat(300);
    let args = ["a".repeat(1000), "bé".repeat(30), "c".to_owned()];
    let run = json!({ "secrets": ["api"], "program": program, "args": args });
    assert_ok(&scene.cli(VaultVerb::Env, &run));
    let text = std::fs::read_to_string(scene.uses_path()).expect("the record of uses");
    let line: Value = serde_json::from_str(text.trim_end()).expect("a JSON line");
    let expected_program = format!("{}\u{2026}", "p".repeat(255));
    assert_eq!(line["program"], json!(expected_program));
    let expected_args = [
        "a".repeat(1000),
        format!("{}\u{2026}", "bé".repeat(11) + "b"),
    ];
    assert_eq!(line["args"], json!(expected_args));
}

#[test]
fn a_record_past_its_limit_keeps_its_newest_half() {
    let scene = Scene::with_vault("correct-horse-vault-cli-c30");
    scene.save_api("correct-horse-vault-hidden-cli-c30");
    let old = json!({
        "verb": "run", "secret": "api", "program": "old", "args": [],
        "time": TIME, "origin": "terminal",
    });
    let line = format!("{old}\n");
    let count = usize::try_from(RECORD_LIMIT).expect("1 MiB fits") / line.len() + 1;
    let path = scene.uses_path();
    std::fs::create_dir_all(path.parent().expect("the key store")).expect("the key store");
    owner_only::write_owner_only(&path, line.repeat(count).as_bytes()).expect("an old record");
    assert_ok(&scene.cli(VaultVerb::Env, &env_of(&["api"])));
    let text = std::fs::read_to_string(&path).expect("the record of uses");
    let half = line.len() * count / 2 + 100;
    assert!(
        text.len() <= half && text.len() > half - 2 * line.len(),
        "{}",
        text.len()
    );
    let lines: Vec<Value> = text
        .lines()
        .map(|l| serde_json::from_str(l).expect("a whole JSON line"))
        .collect();
    let newest = lines.last().expect("a line");
    assert_eq!(newest["program"], "node");
    assert!(owner_only::is_owner_only(&path).expect("the protection reads"));
}

#[test]
fn a_new_field_set_from_the_cli_is_hidden_unless_it_asks_for_text() {
    const HIDDEN: &str = "correct-horse-vault-hidden-cli-c20";
    let scene = Scene::with_vault("correct-horse-vault-cli-c20");
    scene.save_api("correct-horse-vault-hidden-cli-c20-old");
    let set = |field: &str, value: &str, hidden: Option<bool>| {
        let mut payload = json!({ "secret": "api", "field": field, "value": value });
        if let Some(hidden) = hidden {
            payload["hidden"] = json!(hidden);
        }
        assert_ok(&scene.cli(VaultVerb::Set, &payload));
    };
    set("token", HIDDEN, None);
    set("region", "eu", Some(false));
    set("user", "bea", None);
    let shown = scene.cli(VaultVerb::Show, &json!({ "secret": "api" }));
    let kinds: Vec<(&str, &str)> = shown["secret"]["fields"]
        .as_array()
        .expect("the fields")
        .iter()
        .map(|f| {
            (
                f["name"].as_str().unwrap_or(""),
                f["kind"].as_str().unwrap_or(""),
            )
        })
        .collect();
    let expected = [
        ("user", "text"),
        ("value", "hidden"),
        ("token", "hidden"),
        ("region", "text"),
    ];
    assert_eq!(kinds, expected, "{shown}");
    assert!(!shown.to_string().contains(HIDDEN), "{shown}");
}

#[test]
fn a_folder_outside_every_checkout_is_refused() {
    let scene = Scene::with_vault("correct-horse-vault-cli-c17");
    let elsewhere = tempfile::tempdir().expect("a folder outside the checkout");
    let reply = scene.cli_from(elsewhere.path(), VaultVerb::List, &json!({}));
    assert_code(&reply, "vault-folder-outside-projects");
    assert_eq!(
        reply["failure"]["text"]["cause"],
        "this folder is not in a project the daemon knows"
    );
    assert_ok(&scene.cli(VaultVerb::List, &json!({})));
}

#[test]
fn a_closed_vault_fails_every_cli_verb_with_the_open_it_message() {
    let scene = Scene::with_vault("correct-horse-vault-cli-c18");
    scene.save_api("correct-horse-vault-hidden-cli-c18");
    std::fs::write(scene.checkout.path().join("app.env"), "A=1").expect("the file");
    let keys = KeyStore::in_store(scene.store.path());
    let identity = keys
        .identity_path(scene.checkout.path())
        .expect("the identity path");
    std::fs::remove_file(identity).expect("the vault closes");
    for (verb, payload) in cli_payloads() {
        let reply = scene.cli(verb, &payload);
        assert_code(&reply, "vault-closed-for-the-cli");
        let remedy = &reply["failure"]["text"]["remedy"];
        assert_eq!(remedy, "Open the vault in the workbench first.", "{verb:?}");
        let message = reply["message"].as_str().expect("a message");
        assert!(
            message.ends_with("Open the vault in the workbench first."),
            "{message}"
        );
    }
}

/// `reply` with every `time` set to the shared files' time, once it is RFC 3339.
fn at_fixture_time(reply: &Value) -> Value {
    match reply {
        Value::Object(map) => Value::Object(
            map.iter()
                .map(|(k, v)| match v.as_str() {
                    Some(time) if k == "time" => {
                        time.parse::<jiff::Timestamp>().expect("an RFC 3339 time");
                        (k.clone(), json!(TIME))
                    }
                    _ => (k.clone(), at_fixture_time(v)),
                })
                .collect(),
        ),
        Value::Array(list) => Value::Array(list.iter().map(at_fixture_time).collect()),
        other @ (Value::Null | Value::Bool(_) | Value::Number(_) | Value::String(_)) => {
            other.clone()
        }
    }
}

fn assert_shared(reply: &Value, fixture: &str) {
    let shared: Value = serde_json::from_str(fixture).expect("the fixture is JSON");
    assert_eq!(
        at_fixture_time(reply),
        shared,
        "the reply differs from its shared fixture"
    );
}

#[test]
fn the_replies_of_the_cli_verbs_are_their_shared_fixtures() {
    let scene = Scene::with_vault("correct-horse-vault-cli-fixtures");
    scene.save_api("correct-horse-vault-hidden-cli-fixtures");
    let show = scene.cli(VaultVerb::Show, &json!({ "secret": "api" }));
    assert_shared(
        &show,
        include_str!("../../../ui-tests/fixtures/vault.show.json"),
    );
    let env = scene.cli(VaultVerb::Env, &env_of(&["api"]));
    assert_shared(
        &env,
        include_str!("../../../ui-tests/fixtures/vault.env.json"),
    );
    let secrets = scene.operator(VaultVerb::Secrets, &json!({ "repo": "owner/demo" }));
    let with_uses = include_str!("../../../ui-tests/fixtures/vault.secrets--uses.json");
    assert_shared(&secrets, with_uses);
    let set = json!({ "secret": "api", "field": "user", "value": "bea" });
    let set = scene.cli(VaultVerb::Set, &set);
    assert_shared(
        &set,
        include_str!("../../../ui-tests/fixtures/vault.set.json"),
    );
}
