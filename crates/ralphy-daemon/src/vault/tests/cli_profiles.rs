//! Vault profiles: the profiles a secret carries in the body, the set of secrets `vault.env`
//! gives, `dry_run`, and `in`, which names the vault of another registered project.

use std::path::{Path, PathBuf};

use serde_json::{json, Value};

use super::cli::{assert_code, assert_ok, Scene};
use crate::checkout::WORKTREES_REL;
use crate::registry;
use crate::vault::body::{Body, Secret};
use crate::vault::VaultVerb;

/// Saves the secret `name` with one hidden field whose variable is `variable`, in `profiles`.
fn save_in(scene: &Scene, name: &str, variable: &str, profiles: &[&str]) {
    let value = format!("correct-horse-vault-hidden-{name}");
    let fields = json!([{ "name": "token", "kind": "hidden", "env": variable, "value": value }]);
    let payload = json!({
        "repo": "owner/demo", "secret": name, "fields": fields, "profiles": profiles,
    });
    assert_ok(&scene.operator(VaultVerb::SecretSave, &payload));
}

/// `web` in `dev`, `pay` in `prod`, and `misc` in no profile.
fn three_secrets(scene: &Scene) {
    save_in(scene, "web", "WEB_TOKEN", &["dev"]);
    save_in(scene, "pay", "PAY_TOKEN", &["prod"]);
    save_in(scene, "misc", "MISC_TOKEN", &[]);
}

/// The variable names of a `vault.env` reply, sorted.
fn names(reply: &Value) -> Vec<String> {
    let list = reply["env"].as_array().expect("a list of variables");
    let mut names: Vec<String> = list
        .iter()
        .map(|v| v["name"].as_str().expect("a name").to_owned())
        .collect();
    names.sort();
    names
}

fn run_payload() -> Value {
    json!({ "program": "node", "args": ["app.js"] })
}

/// Registers the temp folder `project` as `owner/other`, with a folder `src`, and returns it.
fn register_other(scene: &Scene, project: &Path) -> PathBuf {
    let mut repos = registry::load_from(&scene.registry()).expect("the registry reads");
    repos.upsert("owner/other", &project.to_string_lossy());
    registry::save_to(&repos, &scene.registry()).expect("the registry");
    let folder = project.join("src");
    std::fs::create_dir_all(&folder).expect("a folder of the other project");
    folder
}

/// A folder in an agent worktree of the scene's checkout, as git makes one.
fn agent_worktree_folder(scene: &Scene) -> PathBuf {
    let worktree = scene.checkout.path().join(WORKTREES_REL).join("wt-a");
    std::fs::create_dir_all(worktree.join("src")).expect("the worktree");
    let pointer = format!(
        "gitdir: {}\n",
        scene.checkout.path().join(".git/worktrees/wt-a").display()
    );
    std::fs::write(worktree.join(".git"), pointer).expect("the worktree's git pointer");
    worktree.join("src")
}

fn in_folder(payload: &Value, folder: &Path) -> Value {
    let mut payload = payload.clone();
    payload["in"] = json!(folder.to_string_lossy());
    payload
}

#[test]
fn a_body_with_profiles_reads_back_and_one_without_reads_as_empty() {
    let body = Body {
        secrets: vec![
            Secret {
                name: "api".to_owned(),
                profiles: vec!["dev".to_owned(), "prod".to_owned()],
                ..Secret::default()
            },
            Secret {
                name: "misc".to_owned(),
                ..Secret::default()
            },
        ],
        ..Body::default()
    };
    let written = serde_json::to_value(&body).expect("the body serializes");
    assert_eq!(written["secrets"][0]["profiles"], json!(["dev", "prod"]));
    let misc = written["secrets"][1].as_object().expect("a secret");
    assert!(!misc.contains_key("profiles"), "{written}");
    let read: Body = serde_json::from_value(written).expect("the body reads");
    assert_eq!(read, body);

    let version_1 = r#"{"version":1,"entries":[],"secrets":[{"name":"old","fields":[]}]}"#;
    let old: Body = serde_json::from_str(version_1).expect("a version-1 body reads");
    assert_eq!(old.secrets[0].profiles, Vec::<String>::new());
}

#[test]
fn the_operator_saves_the_profiles_of_a_secret() {
    let scene = Scene::with_vault("correct-horse-vault-profiles-c43");
    save_in(&scene, "api", "API_TOKEN", &["dev", "prod"]);
    let listed = scene.operator(VaultVerb::Secrets, &json!({ "repo": "owner/demo" }));
    assert_ok(&listed);
    assert_eq!(listed["secrets"][0]["profiles"], json!(["dev", "prod"]));
    let only_dev = json!({ "repo": "owner/demo", "secret": "api", "profiles": ["dev"] });
    let saved = scene.operator(VaultVerb::SecretSave, &only_dev);
    assert_eq!(saved["secrets"][0]["profiles"], json!(["dev"]), "{saved}");
}

#[test]
fn a_profile_name_outside_the_rule_is_refused() {
    let scene = Scene::with_vault("correct-horse-vault-profiles-c44");
    save_in(&scene, "api", "API_TOKEN", &["dev"]);
    let long = "a".repeat(33);
    for bad in ["Prod", "a b", long.as_str()] {
        let payload = json!({ "repo": "owner/demo", "secret": "api", "profiles": ["dev", bad] });
        let reply = scene.operator(VaultVerb::SecretSave, &payload);
        assert_code(&reply, "vault-bad-profile");
        let env = json!({ "profile": bad, "program": "node" });
        assert_code(&scene.cli(VaultVerb::Env, &env), "vault-bad-profile");
    }
    let listed = scene.operator(VaultVerb::Secrets, &json!({ "repo": "owner/demo" }));
    assert_eq!(listed["secrets"][0]["profiles"], json!(["dev"]), "{listed}");
    let longest = "a".repeat(32);
    let payload = json!({ "repo": "owner/demo", "secret": "api", "profiles": [longest] });
    assert_ok(&scene.operator(VaultVerb::SecretSave, &payload));
}

#[test]
fn env_with_no_flag_gives_the_dev_secrets_only() {
    let scene = Scene::with_vault("correct-horse-vault-profiles-c45");
    three_secrets(&scene);
    let reply = scene.cli(VaultVerb::Env, &run_payload());
    assert_ok(&reply);
    assert_eq!(names(&reply), ["WEB_TOKEN"]);
}

#[test]
fn env_with_a_profile_and_a_secret_gives_the_union() {
    let scene = Scene::with_vault("correct-horse-vault-profiles-c46");
    three_secrets(&scene);
    let mut payload = run_payload();
    payload["profile"] = json!("prod");
    payload["secrets"] = json!(["misc"]);
    let reply = scene.cli(VaultVerb::Env, &payload);
    assert_ok(&reply);
    assert_eq!(names(&reply), ["MISC_TOKEN", "PAY_TOKEN"]);
    payload["secrets"] = json!(["pay"]);
    let once = scene.cli(VaultVerb::Env, &payload);
    assert_ok(&once);
    assert_eq!(names(&once), ["PAY_TOKEN"], "each secret is given once");
}

#[test]
fn a_profile_no_secret_is_in_is_refused_and_an_empty_dev_is_not() {
    let scene = Scene::with_vault("correct-horse-vault-profiles-c46b");
    save_in(&scene, "pay", "PAY_TOKEN", &["prod"]);
    for more in [
        json!({}),
        json!({ "dry_run": true }),
        json!({ "secrets": ["pay"] }),
    ] {
        let mut payload = run_payload();
        payload["profile"] = json!("staging");
        let fields = more.as_object().expect("an object").clone();
        payload.as_object_mut().expect("an object").extend(fields);
        let reply = scene.cli(VaultVerb::Env, &payload);
        assert_code(&reply, "vault-no-profile");
        assert!(reply.to_string().contains("dev, prod"), "{reply}");
    }
    let dev = scene.cli(VaultVerb::Env, &run_payload());
    assert_ok(&dev);
    assert_eq!(names(&dev), Vec::<String>::new());
}

#[test]
fn a_collision_in_a_profile_fails_before_any_record() {
    let scene = Scene::with_vault("correct-horse-vault-profiles-c47");
    save_in(&scene, "one", "SAME_NAME", &["dev"]);
    save_in(&scene, "two", "SAME_NAME", &["dev"]);
    let reply = scene.cli(VaultVerb::Env, &run_payload());
    assert_code(&reply, "vault-same-variable");
    assert!(!scene.uses_path().exists(), "a refused run is not a use");
}

#[test]
fn a_dry_run_gives_names_and_sources_and_records_no_use() {
    let scene = Scene::with_vault("correct-horse-vault-profiles-c48");
    three_secrets(&scene);
    let payload = json!({ "profile": "prod", "secrets": ["misc"], "dry_run": true });
    let reply = scene.cli(VaultVerb::Env, &payload);
    assert_ok(&reply);
    let list = reply["env"].as_array().expect("a list of variables");
    let mut found: Vec<(&str, &str)> = list
        .iter()
        .map(|v| {
            let object = v.as_object().expect("a variable");
            assert!(!object.contains_key("value"), "{reply}");
            (
                v["name"].as_str().unwrap_or(""),
                v["secret"].as_str().unwrap_or(""),
            )
        })
        .collect();
    found.sort_unstable();
    assert_eq!(found, [("MISC_TOKEN", "misc"), ("PAY_TOKEN", "pay")]);
    assert!(!reply.to_string().contains("correct-horse"), "{reply}");
    assert!(!scene.uses_path().exists(), "a dry run is not a use");
}

#[test]
fn the_record_of_use_carries_the_profile_and_both_folders() {
    let scene = Scene::with_vault("correct-horse-vault-profiles-c49");
    three_secrets(&scene);
    let other = tempfile::tempdir().expect("another project");
    let cwd = register_other(&scene, other.path());
    let mut payload = in_folder(&run_payload(), &scene.folder());
    payload["profile"] = json!("prod");
    assert_ok(&scene.cli_from(&cwd, VaultVerb::Env, &payload));
    let text = std::fs::read_to_string(scene.uses_path()).expect("the record of uses");
    let line: Value = serde_json::from_str(text.trim_end()).expect("one JSON line");
    assert_eq!(line["verb"], "run", "{line}");
    assert_eq!(line["profile"], "prod", "{line}");
    assert_eq!(line["secret"], "pay", "{line}");
    assert_eq!(line["cwd"], json!(cwd.to_string_lossy()), "{line}");
    assert_eq!(
        line["in"],
        json!(scene.folder().to_string_lossy()),
        "{line}"
    );
}

#[test]
fn in_from_a_registered_folder_reaches_the_other_vault() {
    let scene = Scene::with_vault("correct-horse-vault-profiles-c410");
    three_secrets(&scene);
    let other = tempfile::tempdir().expect("another project");
    let cwd = register_other(&scene, other.path());
    let own = scene.cli_from(&cwd, VaultVerb::List, &json!({}));
    assert_code(&own, "vault-missing");
    let payload = in_folder(&json!({}), &scene.folder());
    let listed = scene.cli_from(&cwd, VaultVerb::List, &payload);
    assert_ok(&listed);
    let secrets: Vec<&str> = listed["secrets"]
        .as_array()
        .expect("the secrets")
        .iter()
        .filter_map(|s| s["name"].as_str())
        .collect();
    assert_eq!(secrets, ["web", "pay", "misc"], "{listed}");
}

#[test]
fn in_from_an_agent_worktree_is_refused() {
    let scene = Scene::with_vault("correct-horse-vault-profiles-c411");
    three_secrets(&scene);
    let other = tempfile::tempdir().expect("another project");
    let target = register_other(&scene, other.path());
    let worktree = agent_worktree_folder(&scene);
    assert_ok(&scene.cli_from(&worktree, VaultVerb::List, &json!({})));
    for folder in [target.as_path(), scene.folder().as_path()] {
        let payload = in_folder(&json!({}), folder);
        let reply = scene.cli_from(&worktree, VaultVerb::List, &payload);
        assert_code(&reply, "vault-in-from-worktree");
    }
}

#[test]
fn in_outside_every_registered_project_fails_as_the_current_directory_does() {
    let scene = Scene::with_vault("correct-horse-vault-profiles-c412");
    let elsewhere = tempfile::tempdir().expect("a folder outside every project");
    let by_cwd = scene.cli_from(elsewhere.path(), VaultVerb::List, &json!({}));
    assert_code(&by_cwd, "vault-folder-outside-projects");
    let payload = in_folder(&json!({}), elsewhere.path());
    let by_in = scene.cli(VaultVerb::List, &payload);
    assert_eq!(by_in, by_cwd);
}

#[test]
fn each_shell_is_recorded_as_a_use_with_its_profile() {
    let scene = Scene::with_vault("correct-horse-vault-profiles-c64");
    three_secrets(&scene);
    let payload = json!({ "shell": true, "profile": "prod", "program": "pwsh", "args": [] });
    let reply = scene.cli(VaultVerb::Env, &payload);
    assert_ok(&reply);
    assert_eq!(names(&reply), ["PAY_TOKEN"]);
    assert_eq!(
        (&reply["repo"], &reply["profile"]),
        (&json!("owner/demo"), &json!("prod"))
    );
    let text = std::fs::read_to_string(scene.uses_path()).expect("the record of uses");
    let line: Value = serde_json::from_str(text.trim_end()).expect("one JSON line");
    assert_eq!(line["verb"], "shell", "{line}");
    assert_eq!(line["profile"], "prod", "{line}");
    assert_eq!(line["secret"], "pay", "{line}");
}
