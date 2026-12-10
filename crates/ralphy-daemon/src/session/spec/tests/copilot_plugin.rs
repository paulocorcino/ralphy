//! The plugin folder a Copilot console loads its status hooks from.

use super::*;

#[test]
fn a_copilot_console_loads_the_plugin_folder_and_names_the_status_file() {
    let store = tempfile::tempdir().unwrap();
    let files = crate::agent_state::StatusFiles::for_agent(Agent::Copilot, store.path(), 7);
    let spec = spec_with_status(
        Agent::Copilot,
        store.path(),
        store.path().to_path_buf(),
        "o/r",
        None,
        24,
        80,
        files,
    );

    let at = spec.args.iter().position(|a| a == "--plugin-dir");
    let folder = PathBuf::from(&spec.args[at.expect("a --plugin-dir argument") + 1]);
    assert!(folder.join("plugin.json").is_file(), "{folder:?}");
    assert!(folder.join("hooks.json").is_file(), "{folder:?}");
    let status = store.path().join("7.agent-status.jsonl");
    assert!(
        spec.env.contains(&(
            OsString::from(crate::agent_state::STATUS_ENV),
            status.into_os_string()
        )),
        "{:?}",
        spec.env
    );
    assert!(spec.status.is_some(), "the daemon tails the status file");
}

#[test]
fn a_copilot_console_without_the_files_gets_no_plugin() {
    let store = tempfile::tempdir().unwrap();
    let spec = spec_with_status(
        Agent::Copilot,
        store.path(),
        store.path().to_path_buf(),
        "o/r",
        None,
        24,
        80,
        None,
    );
    assert!(spec.args.is_empty(), "{:?}", spec.args);
}
