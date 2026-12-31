use super::*;
use crate::agent_state::StatusFiles;
use serde_json::{json, Value};

/// The settings file of a console of `agent` in a repo whose
/// `.ralphy/settings.json` holds `body`, and the launch.
fn launch(agent: Agent, body: &str) -> (Option<Value>, SessionSpec) {
    let d = tempfile::tempdir().unwrap();
    let repo = d.path().to_path_buf();
    std::fs::create_dir_all(repo.join(".ralphy")).unwrap();
    std::fs::write(repo.join(".ralphy").join("settings.json"), body).unwrap();
    let files = StatusFiles::for_agent(agent, &d.path().join("sessions"), 1);
    let settings = files.as_ref().and_then(|f| f.settings.clone());
    let spec = spec_with_status(
        agent,
        &repo,
        repo.clone(),
        "owner/ralphy",
        None,
        24,
        80,
        files,
    );
    let document = settings.map(|path| {
        assert!(
            spec.args.contains(&path.clone().into_os_string()),
            "the console must be given the file"
        );
        serde_json::from_str(&std::fs::read_to_string(path).unwrap()).unwrap()
    });
    (document, spec)
}

fn claude_env(body: &str) -> Value {
    let (document, _) = launch(Agent::Claude, body);
    document.expect("a Claude console has a settings file")["env"].clone()
}

/// The limits go in the settings file, never in the process: a variable of
/// the process loses to the `env` of the operator's own settings file.
#[test]
fn a_claude_console_gets_the_limits_of_its_repo_in_its_settings_file() {
    let body = r#"{"claude":{"console_context_limit":250000,
        "console_subagent_model":"sonnet","console_subagent_model_force":true}}"#;
    let (document, spec) = launch(Agent::Claude, body);
    let document = document.unwrap();
    assert_eq!(
        document["env"],
        json!({
            "CLAUDE_CODE_AUTO_COMPACT_WINDOW": "250000",
            "CLAUDE_CODE_SUBAGENT_MODEL": "sonnet",
            "CLAUDE_CODE_SUBAGENT_MODEL_FORCE": "1",
        })
    );
    assert!(document["hooks"]["Stop"].is_array(), "the hooks stay");
    let in_process = |name: &str| spec.env.iter().any(|(k, _)| k == name);
    assert!(!in_process("CLAUDE_CODE_AUTO_COMPACT_WINDOW"));
    assert!(!in_process("CLAUDE_CODE_SUBAGENT_MODEL"));
}

/// Each limit is given alone, and only a value `ralphy config set` accepts:
/// with any other, Claude Code keeps its own choice.
#[test]
fn a_limit_that_is_absent_or_not_valid_gives_no_variable() {
    for body in [
        "{",
        "{}",
        r#"{"claude":{"console_context_limit":99999}}"#,
        r#"{"claude":{"console_context_limit":"250000"}}"#,
        r#"{"claude":{"console_subagent_model":"sonet"}}"#,
        r#"{"claude":{"console_subagent_model_force":true}}"#,
        r#"{"codex":{"console_context_limit":250000}}"#,
    ] {
        assert_eq!(claude_env(body), Value::Null, "settings.json = {body}");
    }
    assert_eq!(
        claude_env(r#"{"claude":{"console_context_limit":100000}}"#),
        json!({"CLAUDE_CODE_AUTO_COMPACT_WINDOW": "100000"})
    );
    assert_eq!(
        claude_env(r#"{"claude":{"console_subagent_model":"haiku"}}"#),
        json!({"CLAUDE_CODE_SUBAGENT_MODEL": "haiku"}),
        "without the switch, Claude may still ask for another model"
    );
}

// pin: the daemon reads the limits under the adapter's own keys —
// the daemon cannot import the adapter, so only the adapter's source shows it.
#[test]
fn the_limit_keys_match_the_adapters_own_schema() {
    let src = include_str!("../../../../../ralphy-agent-claude/src/settings.rs");
    for field in [
        "pub console_context_limit: Option<u64>,",
        "pub console_subagent_model: Option<String>,",
        "pub console_subagent_model_force: bool,",
    ] {
        assert!(
            src.contains(field),
            "the adapter renamed or retyped {field}"
        );
    }
}
