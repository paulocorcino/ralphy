//! `vault.env` of the CLI on a temp checkout: the variable names, the collisions, and the
//! record of uses.

use serde_json::{json, Value};

use super::cli::{assert_code, assert_ok, env_of, variables, Scene, TIME};
use crate::owner_only;
use crate::vault::uses::RECORD_LIMIT;
use crate::vault::VaultVerb;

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
