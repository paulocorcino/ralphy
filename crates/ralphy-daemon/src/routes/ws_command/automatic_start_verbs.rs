//! `consoles.automatic-start` and `consoles.automatic-start.status` (ADR-0083
//! amendment 2026-12-28, D10): whether this daemon starts again the consoles
//! that were active. The verbs are never relayed to a peer.

use super::{store_dir, CommandCtx};
use crate::protocol::Command;
use crate::wording::failure_reply;
use crate::{automatic_start, dispatch, DaemonFailure};

/// The one reply to `verb` when it is an automatic start verb, else `None`.
pub(super) fn answer(
    ctx: &CommandCtx,
    cmd: &Command,
    verb: dispatch::Verb,
) -> Option<serde_json::Value> {
    if verb == dispatch::Verb::ConsolesAutomaticStart {
        Some(change(ctx, cmd))
    } else if verb == dispatch::Verb::ConsolesAutomaticStartStatus {
        Some(status(ctx))
    } else {
        None
    }
}

fn change(ctx: &CommandCtx, cmd: &Command) -> serde_json::Value {
    let on = cmd.payload.get("on").and_then(serde_json::Value::as_bool);
    let Some(on) = on else {
        return failure_reply(&DaemonFailure::AutomaticStartBadOptions.failure(&[]));
    };
    if let Err(e) = automatic_start::turn(&store_dir(&ctx.peers_dir), on) {
        let error = format!("{e:#}");
        tracing::warn!(error, "the automatic start setting was not saved");
        return failure_reply(&DaemonFailure::AutomaticStartNotSaved.failure(&[]));
    }
    status(ctx)
}

fn status(ctx: &CommandCtx) -> serde_json::Value {
    let on = automatic_start::is_on(&store_dir(&ctx.peers_dir));
    serde_json::json!({ "status": "ok", "on": on })
}

#[cfg(test)]
mod tests {
    use super::super::survey_verbs::tests::ctx;
    use super::*;

    #[tokio::test]
    async fn the_automatic_start_is_on_until_the_operator_turns_it_off() {
        let dir = tempfile::tempdir().expect("a temporary store");
        let ctx = ctx(dir.path());
        let ask = |verb: &str, payload: serde_json::Value| {
            let cmd = Command {
                id: 1,
                verb: verb.to_owned(),
                payload,
            };
            let verb = dispatch::Verb::from_query(verb).expect("a verb of the daemon");
            answer(&ctx, &cmd, verb).expect("the verb is answered here")
        };
        let (set, get) = (
            "consoles.automatic-start",
            "consoles.automatic-start.status",
        );
        crate::tests::golden::check(get, ask(get, serde_json::json!({})), &[]);
        let bad = ask(set, serde_json::json!({ "on": "no" }));
        assert_eq!(bad["failure"]["code"], "automatic-start-bad-options");

        let file = dir.path().join("daemon.toml");
        std::fs::write(&file, "[consoles]\nautomatic_sleep = true\n").expect("a setting");
        let off = ask(set, serde_json::json!({ "on": false }));
        crate::tests::golden::check(set, off, &[]);
        assert!(!automatic_start::is_on(dir.path()));
        let kept = crate::console_settings::read(dir.path());
        assert_eq!(kept.get("automatic_sleep"), Some(&true.into()));

        std::fs::write(&file, "not toml").expect("the file is broken");
        let reply = ask(set, serde_json::json!({ "on": false }));
        assert_eq!(reply["failure"]["code"], "automatic-start-not-saved");
    }
}
