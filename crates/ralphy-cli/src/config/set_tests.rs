use super::*;

fn workspace() -> (Workspace, tempfile::TempDir) {
    let dir = tempfile::tempdir().expect("a temp dir");
    (Workspace::new(dir.path()), dir)
}

/// A blank value is refused before anything is written, with the hint to
/// use `config unset` instead.
#[test]
fn set_refuses_an_empty_value() {
    let (ws, _dir) = workspace();
    let err = set(&ws, "verify.command", "   ").unwrap_err();
    assert_eq!(
        err.to_string(),
        "value for 'verify.command' must not be empty — use `config unset \
         verify.command` to clear it"
    );
    assert!(!ws.settings_path().exists(), "nothing is written");
}

/// Both commands go through the lock of the settings, so two of them at the
/// same time lose no key.
#[test]
fn set_and_unset_take_the_lock_of_the_settings() {
    let (ws, _dir) = workspace();
    let lock = ws.ralphy_dir().join("settings.json.lock");
    set(&ws, "base_branch", "dev").unwrap();
    assert!(lock.exists(), "set");
    std::fs::remove_file(&lock).unwrap();
    unset(&ws, "base_branch").unwrap();
    assert!(lock.exists(), "unset");
}

/// `verify.require_verify_gate` takes only `true` or `false`.
#[test]
fn set_refuses_a_verify_gate_that_is_not_a_bool() {
    let (ws, _dir) = workspace();
    let err = set(&ws, "verify.require_verify_gate", "maybe").unwrap_err();
    assert_eq!(
        err.to_string(),
        "verify.require_verify_gate must be 'true' or 'false', got 'maybe'"
    );
    assert_eq!(
        Settings::load(&ws).unwrap().verify.require_verify_gate,
        None
    );
}

/// `claude.console_name` takes only `true` or `false`.
#[test]
fn set_refuses_a_console_name_that_is_not_a_bool() {
    let (ws, _dir) = workspace();
    let err = set(&ws, "claude.console_name", "yes").unwrap_err();
    assert_eq!(
        err.to_string(),
        "claude.console_name must be 'true' or 'false', got 'yes'"
    );
    let claude: ClaudeSettings = Settings::load(&ws)
        .unwrap()
        .agent_settings(ClaudeSettings::SECTION)
        .unwrap();
    assert!(!claude.console_name);
}

/// `claude.console_classic_screen` takes only `true` or `false`, a `true`
/// lands in the field the daemon's launch path reads and in the JSON view the
/// Settings dialog reads back, and `unset` turns it off again.
#[test]
fn set_writes_the_classic_screen_opt_in_as_a_bool() {
    let (ws, _dir) = workspace();
    let err = set(&ws, "claude.console_classic_screen", "on").unwrap_err();
    assert_eq!(
        err.to_string(),
        "claude.console_classic_screen must be 'true' or 'false', got 'on'"
    );
    set(&ws, "claude.console_classic_screen", "true").unwrap();
    let claude: ClaudeSettings = Settings::load(&ws)
        .unwrap()
        .agent_settings(ClaudeSettings::SECTION)
        .unwrap();
    assert!(claude.console_classic_screen);
    assert!(!claude.console_name, "the other opt-in stays off");
    assert_eq!(
        config_json(&ws).unwrap()["claude.console_classic_screen"],
        serde_json::json!(true),
        "the dialog reads the opt-in back from the JSON view"
    );

    unset(&ws, "claude.console_classic_screen").unwrap();
    let claude: ClaudeSettings = Settings::load(&ws)
        .unwrap()
        .agent_settings(ClaudeSettings::SECTION)
        .unwrap();
    assert!(!claude.console_classic_screen, "unset turns the opt-in off");
    assert_eq!(
        config_json(&ws).unwrap()["claude.console_classic_screen"],
        serde_json::json!(false)
    );
}

/// The limits of a Claude console: a value Claude Code would change or refuse
/// is refused here, a good one reaches the JSON view the Settings dialog
/// reads, and `unset` gives the choice back to Claude.
#[test]
fn set_checks_the_limits_of_a_claude_console() {
    let (ws, _dir) = workspace();
    for (key, bad, why) in [
        (
            "claude.console_context_limit",
            "99999",
            "use 100000 to 1000000 tokens for claude.console_context_limit, not '99999'",
        ),
        (
            "claude.console_context_limit",
            "250k",
            "use 100000 to 1000000 tokens for claude.console_context_limit, not '250k'",
        ),
        (
            "claude.console_subagent_model",
            "sonet",
            "claude.console_subagent_model must be one of haiku, sonnet, opus, fable, got 'sonet'",
        ),
        (
            "claude.console_subagent_model_force",
            "on",
            "claude.console_subagent_model_force must be 'true' or 'false', got 'on'",
        ),
    ] {
        assert_eq!(set(&ws, key, bad).unwrap_err().to_string(), why);
    }
    for (key, value, shown, cleared) in [
        (
            "claude.console_context_limit",
            "250000",
            serde_json::json!(250_000),
            serde_json::Value::Null,
        ),
        (
            "claude.console_subagent_model",
            "sonnet",
            serde_json::json!("sonnet"),
            serde_json::Value::Null,
        ),
        (
            "claude.console_subagent_model_force",
            "true",
            serde_json::json!(true),
            serde_json::json!(false),
        ),
    ] {
        set(&ws, key, value).unwrap();
        assert_eq!(config_json(&ws).unwrap()[key], shown, "{key} set");
        unset(&ws, key).unwrap();
        assert_eq!(config_json(&ws).unwrap()[key], cleared, "{key} unset");
    }
}

const WAIVER: &str = "claude.run_without_guard_proof_i_understand_the_risk";

/// The raw `claude` section of `.ralphy/settings.json`.
fn claude_section(ws: &Workspace) -> serde_json::Value {
    let raw = std::fs::read_to_string(ws.settings_path()).expect("settings.json");
    let v: serde_json::Value = serde_json::from_str(&raw).expect("settings.json is JSON");
    v["claude"].clone()
}

/// The hook proof waiver is a plain `true` under `claude` in the file, the
/// JSON view shows it, and `unset` removes the key from the file.
#[test]
fn set_writes_the_guard_proof_waiver_as_a_bool() {
    let (ws, _dir) = workspace();
    set(&ws, WAIVER, "true").unwrap();
    assert_eq!(
        claude_section(&ws)["run_without_guard_proof_i_understand_the_risk"],
        serde_json::json!(true)
    );
    assert_eq!(config_json(&ws).unwrap()[WAIVER], serde_json::json!(true));

    unset(&ws, WAIVER).unwrap();
    let claude = claude_section(&ws);
    assert!(
        claude
            .get("run_without_guard_proof_i_understand_the_risk")
            .is_none(),
        "unset removes the key: {claude}"
    );
    assert_eq!(config_json(&ws).unwrap()[WAIVER], serde_json::json!(false));
}

/// The waiver takes only `true` or `false`.
#[test]
fn set_refuses_a_guard_proof_waiver_that_is_not_a_bool() {
    let (ws, _dir) = workspace();
    let err = set(&ws, WAIVER, "maybe").unwrap_err();
    assert_eq!(
        err.to_string(),
        format!("{WAIVER} must be 'true' or 'false', got 'maybe'")
    );
}

/// The file keeps a list of names, not the text that was typed.
#[test]
fn a_list_is_stored_as_its_names() {
    let (ws, _dir) = workspace();
    set(&ws, "worktree.copy", " .env, ,.vscode/ ,").unwrap();
    let copy = |ws: &Workspace| Settings::load(ws).unwrap().worktree.copy;
    assert_eq!(copy(&ws), [".env", ".vscode/"]);

    set(&ws, "worktree.copy", " , ").unwrap_err();
    assert_eq!(
        copy(&ws),
        [".env", ".vscode/"],
        "a list with no name changes nothing"
    );
}

/// A gate with no time would fail every issue; an idle limit of 0 is "off".
#[test]
fn the_gate_needs_a_minute_and_the_idle_limit_does_not() {
    let (ws, _dir) = workspace();
    for bad in ["0", "-1", "abc"] {
        let error = set(&ws, "verify.timeout_minutes", bad).unwrap_err();
        assert!(error.to_string().contains("at least 1"), "{bad}: {error}");
    }
    set(&ws, "idle_minutes", "0").unwrap();
    set(&ws, "idle_minutes", "soon").unwrap_err();
    let stored = Settings::load(&ws).unwrap();
    assert_eq!(stored.verify.timeout_minutes, None);
    assert_eq!(stored.idle_minutes, Some(0));
}
