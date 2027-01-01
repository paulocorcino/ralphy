//! The Grok Build sessions in the interactive records of the daemon.

use crate::registry::RegistryStore;
use crate::usage::interactive_records;
use crate::StorePaths;

#[test]
fn the_sessions_of_the_grok_build_home_are_in_the_records() {
    let home = tempfile::tempdir().expect("a temp dir");
    let session = home.path().join("agent-host/sessions/grok-console");
    std::fs::create_dir_all(&session).expect("the session folder");
    let usage = r#"{"updatedAt":"2027-01-01T18:12:17Z","session":{"modelUsage":{
        "grok-4.7":{"inputTokens":50,"outputTokens":3,"cachedReadTokens":40}}}}"#;
    std::fs::write(session.join("usage.json"), usage).expect("usage.json");
    let stores = StorePaths {
        grok_home: home.path().to_path_buf(),
        ..StorePaths::default()
    };

    let records = interactive_records(&stores, &RegistryStore::default(), &[], None);

    assert_eq!(records.len(), 1, "{records:?}");
    assert_eq!(records[0]["agent"], "grok");
    assert_eq!(records[0]["session_id"], "grok-console");
    assert_eq!(records[0]["tokens"]["input"], 10);
}
