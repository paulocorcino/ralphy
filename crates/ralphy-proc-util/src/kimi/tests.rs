use super::*;

const EXE: &str = if cfg!(windows) {
    r"C:\Program Files\ralphy.exe"
} else {
    "/opt/it's/ralphy"
};

fn config(home: &Path) -> toml::Table {
    let text = std::fs::read_to_string(home.join("config.toml")).unwrap();
    text.parse().unwrap()
}

/// The value of `key` in each hook, in order.
fn hook_values(home: &Path, key: &str) -> Vec<String> {
    let config = config(home);
    let hooks = config["hooks"].as_array().unwrap();
    let text = |h: &toml::Value| h[key].as_str().unwrap().to_owned();
    hooks.iter().map(text).collect()
}

fn commands(home: &Path) -> Vec<String> {
    hook_values(home, "command")
}

#[test]
fn the_owned_home_is_in_the_ralphy_folder() {
    let home = std::env::temp_dir();
    let owned = owned_home_with(None, Some(home.clone())).unwrap();
    assert_eq!(owned, home.join(".ralphy").join("kimi-home"));
    let moved = owned_home_with(Some("store".into()), Some(home)).unwrap();
    assert!(moved.is_absolute());
    assert!(moved.ends_with(Path::new("store").join("kimi-home")));
}

#[test]
fn a_new_home_gets_the_hooks_and_no_import_question() {
    let dir = tempfile::tempdir().unwrap();
    let home = dir.path().join("kimi-home");
    prepare_home(&home, Path::new(EXE)).unwrap();
    let quoted = if cfg!(windows) {
        r#""C:\Program Files\ralphy.exe" hook status kimi"#
    } else {
        r"'/opt/it'\''s/ralphy' hook status kimi"
    };
    assert_eq!(commands(&home), vec![quoted; 10]);
    let events = [
        "SessionStart",
        "UserPromptSubmit",
        "PreToolUse",
        "PostToolUse",
        "PostToolUseFailure",
        "PermissionRequest",
        "PermissionResult",
        "Stop",
        "StopFailure",
        "Interrupt",
    ];
    assert_eq!(hook_values(&home, "event"), events);
    assert!(home.join(".skip-migration-from-kimi-cli").is_file());
    assert!(!signed_in(&home));
}

/// Kimi writes the models and the settings of the operator into the same file.
#[test]
fn the_operators_keys_and_hooks_stay_and_the_old_program_goes() {
    let home = tempfile::tempdir().unwrap();
    let path = home.path().join("config.toml");
    let own = concat!(
        "# my model\ndefault_model = \"k3\"\n",
        "[[hooks]]\nevent = \"Stop\"\ncommand = \"notify\"\n",
    );
    std::fs::write(&path, own).unwrap();
    prepare_home(home.path(), Path::new("/old/ralphy")).unwrap();
    prepare_home(home.path(), Path::new(EXE)).unwrap();
    let text = std::fs::read_to_string(&path).unwrap();
    assert!(text.starts_with("# my model\n"), "{text}");
    assert_eq!(config(home.path())["default_model"].as_str(), Some("k3"));
    let commands = commands(home.path());
    assert_eq!(commands.len(), STATUS_EVENTS.len() + 1);
    assert_eq!(commands[0], "notify");
    assert!(!commands.iter().any(|c| c.contains("old")), "{commands:?}");
}

/// A file that is already right keeps its text, the comments too.
#[test]
fn a_ready_home_is_not_written_again() {
    let home = tempfile::tempdir().unwrap();
    prepare_home(home.path(), Path::new(EXE)).unwrap();
    let path = home.path().join("config.toml");
    let text = format!("# mine\n{}", std::fs::read_to_string(&path).unwrap());
    std::fs::write(&path, &text).unwrap();
    prepare_home(home.path(), Path::new(EXE)).unwrap();
    assert_eq!(std::fs::read_to_string(&path).unwrap(), text);
}

#[test]
fn a_config_that_is_not_toml_is_an_error_and_stays() {
    let home = tempfile::tempdir().unwrap();
    let path = home.path().join("config.toml");
    std::fs::write(&path, "not toml [").unwrap();
    assert!(prepare_home(home.path(), Path::new(EXE)).is_err());
    assert_eq!(std::fs::read_to_string(&path).unwrap(), "not toml [");
}
