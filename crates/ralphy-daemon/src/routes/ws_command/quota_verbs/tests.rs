use std::path::Path;
use std::sync::Arc;

use super::*;

fn ctx(dir: &Path) -> CommandCtx {
    CommandCtx {
        registry_path: dir.join("registry.json"),
        peers_dir: dir.join("peers"),
        daemon_id: Some("here".to_owned()),
        sessions: Arc::new(crate::session::SessionManager::new()),
        containers: crate::containers::Containers::new(
            dir,
            ralphy_containers::EngineSearch::default(),
        ),
        secret_ok: true,
        bound_port: 0,
        cloud_storage: None,
        cloud_now: crate::peer::cloud_sender::SendNow::default(),
        host_updates: crate::update_job::UpdateJobs::of(dir, tokio::sync::broadcast::channel(1).0),
    }
}

fn command(payload: serde_json::Value) -> Command {
    Command {
        id: 3,
        verb: "quota.enable".to_owned(),
        payload,
    }
}

fn enable(dir: &Path, payload: serde_json::Value) -> serde_json::Value {
    answer(&ctx(dir), &command(payload), dispatch::Verb::QuotaEnable)
        .expect("quota.enable is answered here")
}

#[test]
fn the_quota_enable_verb_writes_the_daemon_setting() {
    let dir = tempfile::tempdir().expect("a temp dir is writable");
    let file = dir.path().join("daemon.toml");
    std::fs::write(&file, "name = \"anvil\"\nport = 7300\n").expect("a daemon.toml");

    let reply = enable(dir.path(), serde_json::json!({ "enabled": false }));

    assert_eq!(reply["status"], "ok", "{reply}");
    let text = std::fs::read_to_string(&file).expect("daemon.toml reads");
    let table: toml::Table = text.parse().expect("daemon.toml is TOML");
    assert_eq!(table["plan_quota"].as_bool(), Some(false), "{text}");
    assert_eq!(table["name"].as_str(), Some("anvil"), "{text}");
    assert_eq!(table["port"].as_integer(), Some(7300), "{text}");
}

#[test]
fn the_quota_enable_reply_is_the_shared_reply() {
    let dir = tempfile::tempdir().expect("a temp dir is writable");
    let reply = enable(dir.path(), serde_json::json!({ "enabled": false }));
    crate::tests::golden::check("quota.enable", reply, &[]);
}

#[test]
fn a_quota_enable_with_no_boolean_changes_nothing() {
    let dir = tempfile::tempdir().expect("a temp dir is writable");
    let reply = enable(dir.path(), serde_json::json!({ "enabled": "no" }));
    assert_eq!(reply["status"], "error", "{reply}");
    assert!(!dir.path().join("daemon.toml").exists());
}

#[test]
fn another_verb_is_not_answered_here() {
    let dir = tempfile::tempdir().expect("a temp dir is writable");
    let reply = answer(
        &ctx(dir.path()),
        &command(serde_json::json!({})),
        dispatch::Verb::RunsList,
    );
    assert_eq!(reply, None);
}
