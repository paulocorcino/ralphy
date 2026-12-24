//! `consoles.automatic-sleep` and `consoles.automatic-sleep.status` (ADR-0083
//! amendment 2026-12-23 (2)): the idle-time trigger of this daemon. The
//! setting is the daemon's own; the verbs are never relayed to a peer.

use super::{store_dir, CommandCtx};
use crate::auto_sleep::Setting;
use crate::protocol::Command;
use crate::wording::failure_reply;
use crate::{dispatch, DaemonFailure};

/// The one reply to `verb` when it is an automatic sleep verb, else `None`.
pub(super) fn answer(
    ctx: &CommandCtx,
    cmd: &Command,
    verb: dispatch::Verb,
) -> Option<serde_json::Value> {
    if verb == dispatch::Verb::ConsolesAutomaticSleep {
        Some(change(ctx, cmd))
    } else if verb == dispatch::Verb::ConsolesAutomaticSleepStatus {
        Some(status(ctx))
    } else {
        None
    }
}

/// The setting `cmd` asks for: `on`, and `minutes` when it changes too.
fn asked(cmd: &Command, now: Setting) -> Option<Setting> {
    let on = cmd.payload.get("on")?.as_bool()?;
    let minutes = match cmd.payload.get("minutes") {
        None => now.minutes(),
        Some(minutes) => u32::try_from(minutes.as_u64()?).ok()?,
    };
    Setting::new(on, minutes)
}

fn change(ctx: &CommandCtx, cmd: &Command) -> serde_json::Value {
    let trigger = ctx.sessions.auto_sleep();
    let Some(setting) = asked(cmd, trigger.setting()) else {
        return failure_reply(&DaemonFailure::AutomaticSleepBadOptions.failure(&[]));
    };
    if let Err(e) = setting.save(&store_dir(&ctx.peers_dir)) {
        tracing::warn!(
            error = format!("{e:#}"),
            "the automatic sleep setting was not saved"
        );
        return failure_reply(&DaemonFailure::AutomaticSleepNotSaved.failure(&[]));
    }
    trigger.follow(setting, &ctx.sessions);
    status(ctx)
}

fn status(ctx: &CommandCtx) -> serde_json::Value {
    let setting = ctx.sessions.auto_sleep().setting();
    serde_json::json!({
        "status": "ok",
        "on": setting.on,
        "minutes": setting.minutes(),
    })
}

#[cfg(test)]
mod tests {
    use super::super::survey_verbs::tests::ctx;
    use super::*;

    fn ask(ctx: &CommandCtx, verb: &str, payload: serde_json::Value) -> serde_json::Value {
        let cmd = Command {
            id: 1,
            verb: verb.to_owned(),
            payload,
        };
        let verb = dispatch::Verb::from_query(verb).expect("a verb of the daemon");
        answer(ctx, &cmd, verb).expect("the verb is answered here")
    }

    #[tokio::test]
    async fn the_operator_sets_the_idle_time_of_this_daemon() {
        let dir = tempfile::tempdir().expect("a temporary store");
        let ctx = ctx(dir.path());
        let verb = "consoles.automatic-sleep";
        let status = ask(
            &ctx,
            "consoles.automatic-sleep.status",
            serde_json::json!({}),
        );
        crate::tests::golden::check("consoles.automatic-sleep.status", status, &[]);

        for payload in [
            serde_json::json!({ "minutes": 90 }),
            serde_json::json!({ "on": true, "minutes": 9 }),
            serde_json::json!({ "on": true, "minutes": "90" }),
        ] {
            let reply = ask(&ctx, verb, payload);
            assert_eq!(reply["failure"]["code"], "automatic-sleep-bad-options");
            assert_eq!(Setting::load(dir.path()), Setting::default());
        }
        let on = ask(&ctx, verb, serde_json::json!({ "on": true, "minutes": 90 }));
        crate::tests::golden::check("consoles.automatic-sleep", on, &[]);
        assert_eq!(Some(Setting::load(dir.path())), Setting::new(true, 90));

        let file = dir.path().join("daemon.toml");
        std::fs::write(&file, "not toml").expect("the file is broken");
        let reply = ask(&ctx, verb, serde_json::json!({ "on": false }));
        assert_eq!(reply["failure"]["code"], "automatic-sleep-not-saved");
        assert!(ctx.sessions.auto_sleep().setting().on, "nothing changed");
        std::fs::remove_file(&file).expect("the broken file goes");

        let off = ask(&ctx, verb, serde_json::json!({ "on": false }));
        assert_eq!((&off["on"], &off["minutes"]), (&false.into(), &90.into()));
    }
}
