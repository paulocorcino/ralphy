//! `consoles.survey` and `consoles.survey.status` (ADR-0083 D17, ADR-0088 D9):
//! turn the console survey of this daemon on or off, and say if it is on. The
//! setting is the daemon's own; the verbs are never relayed to a peer.

use super::{store_dir, CommandCtx};
use crate::process_registry::survey;
use crate::protocol::Command;
use crate::wording::failure_reply;
use crate::{dispatch, DaemonFailure};

/// The one reply to `verb` when it is a survey verb, else `None`.
pub(super) fn answer(
    ctx: &CommandCtx,
    cmd: &Command,
    verb: dispatch::Verb,
) -> Option<serde_json::Value> {
    if verb == dispatch::Verb::ConsolesSurvey {
        Some(turn(ctx, cmd))
    } else if verb == dispatch::Verb::ConsolesSurveyStatus {
        Some(status(ctx))
    } else {
        None
    }
}

fn turn(ctx: &CommandCtx, cmd: &Command) -> serde_json::Value {
    let Some(on) = cmd.payload.get("on").and_then(serde_json::Value::as_bool) else {
        return failure_reply(&DaemonFailure::SurveyBadOptions.failure(&[]));
    };
    let store = store_dir(&ctx.peers_dir);
    if let Err(e) = survey::set_enabled(&store, on) {
        tracing::warn!(
            error = format!("{e:#}"),
            "the console survey setting was not saved"
        );
        return failure_reply(&DaemonFailure::SurveySettingNotSaved.failure(&[]));
    }
    if on {
        ctx.sessions.survey().start(&ctx.sessions, &store);
    } else {
        ctx.sessions.survey().stop();
    }
    status(ctx)
}

fn status(ctx: &CommandCtx) -> serde_json::Value {
    let dir = store_dir(&ctx.peers_dir).join(survey::DIR);
    serde_json::json!({
        "status": "ok",
        "on": ctx.sessions.survey().is_on(),
        "dir": dir.to_string_lossy(),
    })
}

#[cfg(test)]
pub(super) mod tests {
    use std::path::Path;
    use std::sync::Arc;

    use super::*;

    /// A command context over the store `dir`.
    pub(in crate::routes::ws_command) fn ctx(dir: &Path) -> CommandCtx {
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
            host_updates: crate::update_job::UpdateJobs::of(
                dir,
                tokio::sync::broadcast::channel(1).0,
            ),
        }
    }

    fn turn_with(ctx: &CommandCtx, payload: serde_json::Value) -> serde_json::Value {
        let cmd = Command {
            id: 1,
            verb: "consoles.survey".to_owned(),
            payload,
        };
        answer(ctx, &cmd, dispatch::Verb::ConsolesSurvey).expect("the survey verb is answered")
    }

    #[tokio::test]
    async fn the_survey_verb_wants_a_boolean() {
        let dir = tempfile::tempdir().expect("a temporary store");
        let ctx = ctx(dir.path());
        for payload in [
            serde_json::json!({ "on": "yes" }),
            serde_json::json!({ "on": 1 }),
            serde_json::json!({}),
        ] {
            let reply = turn_with(&ctx, payload);
            assert_eq!(reply["status"], "error");
            assert_eq!(reply["failure"]["code"], "survey-bad-options");
            assert!(!ctx.sessions.survey().is_on());
            assert!(!survey::enabled(dir.path()));
        }
        let reply = turn_with(&ctx, serde_json::json!({ "on": true }));
        assert_eq!(reply["on"], true);
        assert!(survey::enabled(dir.path()));
        crate::tests::golden::check("consoles.survey", reply, &["/dir"]);
        let status = answer(&ctx, &status_cmd(), dispatch::Verb::ConsolesSurveyStatus)
            .expect("the status verb is answered");
        assert_eq!(status["on"], true);
        crate::tests::golden::check("consoles.survey.status", status, &["/dir"]);
    }

    fn status_cmd() -> Command {
        Command {
            id: 2,
            verb: "consoles.survey.status".to_owned(),
            payload: serde_json::json!({}),
        }
    }
}
