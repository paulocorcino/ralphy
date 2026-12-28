//! `containers.enable` on the command socket and `POST /api/command` (ADR-0105
//! D22): turn the containers view of this daemon on or off. The setting is the
//! daemon's own, and the verb is never relayed to a peer.

use super::{store_dir, CommandCtx};
use crate::protocol::Command;
use crate::wording::failure_reply;
use crate::{containers, dispatch, DaemonFailure};

/// The one reply to `verb` when it is `containers.enable`, else `None`.
pub(super) fn answer(
    ctx: &CommandCtx,
    cmd: &Command,
    verb: dispatch::Verb,
) -> Option<serde_json::Value> {
    (verb == dispatch::Verb::ContainersEnable).then(|| turn(ctx, cmd))
}

fn turn(ctx: &CommandCtx, cmd: &Command) -> serde_json::Value {
    let asked = cmd.payload.get("enabled");
    let Some(on) = asked.and_then(serde_json::Value::as_bool) else {
        return failure_reply(&DaemonFailure::ContainersBadOptions.failure(&[]));
    };
    if let Err(e) = containers::set_enabled(&store_dir(&ctx.peers_dir), on) {
        let error = format!("{e:#}");
        tracing::warn!(error, "the containers setting was not saved");
        return failure_reply(&DaemonFailure::ContainersSettingNotSaved.failure(&[]));
    }
    serde_json::json!({ "status": "ok", "enabled": on })
}

#[cfg(test)]
mod tests {
    use super::super::survey_verbs::tests::ctx;
    use super::*;

    fn turn_with(store: &std::path::Path, payload: serde_json::Value) -> serde_json::Value {
        let cmd = Command {
            id: 1,
            verb: "containers.enable".to_owned(),
            payload,
        };
        answer(&ctx(store), &cmd, dispatch::Verb::ContainersEnable).expect("the verb is answered")
    }

    #[test]
    fn the_containers_switch_keeps_the_other_settings() {
        let dir = tempfile::tempdir().expect("a temporary store");
        let file = dir.path().join("daemon.toml");
        std::fs::write(&file, "port = 7300\n").expect("a daemon.toml");

        let reply = turn_with(dir.path(), serde_json::json!({ "enabled": false }));

        crate::tests::golden::check("containers.enable", reply, &[]);
        let text = std::fs::read_to_string(&file).expect("daemon.toml reads");
        let table: toml::Table = text.parse().expect("daemon.toml is TOML");
        assert_eq!(table["containers"].as_bool(), Some(false), "{text}");
        assert_eq!(table["port"].as_integer(), Some(7300), "{text}");
    }

    #[test]
    fn a_containers_switch_with_no_boolean_changes_nothing() {
        let dir = tempfile::tempdir().expect("a temporary store");
        let reply = turn_with(dir.path(), serde_json::json!({ "enabled": "no" }));
        assert_eq!(reply["failure"]["code"], "containers-bad-options");
        assert!(!dir.path().join("daemon.toml").exists());
    }
}
