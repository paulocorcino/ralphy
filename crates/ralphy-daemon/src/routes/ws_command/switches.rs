//! The verbs of the switches in `daemon.toml`, answered on the blocking pool:
//! a save can wait some seconds for the lock of the file.

use super::{
    automatic_sleep_verbs, automatic_start_verbs, containers_verbs, quota_verbs, survey_verbs,
    CommandCtx,
};
use crate::dispatch::{EffectClass, Verb};
use crate::protocol::Command;
use crate::routes::blocking_read;
use crate::wording::failure_reply;
use crate::DaemonFailure;

/// The failure of each verb that saves a switch.
const NOT_SAVED: [(Verb, DaemonFailure); 5] = [
    (Verb::QuotaEnable, DaemonFailure::QuotaSettingNotSaved),
    (
        Verb::ContainersEnable,
        DaemonFailure::ContainersSettingNotSaved,
    ),
    (Verb::ConsolesSurvey, DaemonFailure::SurveySettingNotSaved),
    (
        Verb::ConsolesAutomaticSleep,
        DaemonFailure::AutomaticSleepNotSaved,
    ),
    (
        Verb::ConsolesAutomaticStart,
        DaemonFailure::AutomaticStartNotSaved,
    ),
];

/// The one reply to `verb` when it changes or reads a switch, else `None`.
pub(super) async fn answer(
    ctx: &CommandCtx,
    cmd: &Command,
    verb: Verb,
) -> Option<serde_json::Value> {
    if verb.effect_class() != EffectClass::Native {
        return None;
    }
    let (ctx, cmd) = (ctx.clone(), cmd.clone());
    let answered = blocking_read(move || {
        quota_verbs::answer(&ctx, &cmd, verb)
            .or_else(|| containers_verbs::answer(&ctx, &cmd, verb))
            .or_else(|| survey_verbs::answer(&ctx, &cmd, verb))
            .or_else(|| automatic_sleep_verbs::answer(&ctx, &cmd, verb))
            .or_else(|| automatic_start_verbs::answer(&ctx, &cmd, verb))
    });
    // The outer `None` is a task that panicked or that the end of the daemon stopped.
    answered.await.unwrap_or_else(|| {
        let mut failures = NOT_SAVED.iter();
        let (_, failure) = failures.find(|(saves, _)| *saves == verb)?;
        Some(failure_reply(&failure.failure(&[])))
    })
}
