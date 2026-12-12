//! `quota.enable` on the command socket and `POST /api/command` (ADR-0098 D21): turn the plan
//! quota of this daemon on or off. It writes the `plan_quota` key of the daemon's own
//! `daemon.toml` and is never relayed to a peer.

use super::{store_dir, CommandCtx};
use crate::protocol::Command;
use crate::wording::failure_reply;
use crate::{dispatch, quota, DaemonFailure};

/// The one reply to `verb` when it is `quota.enable`, else `None`.
pub(super) fn answer(
    ctx: &CommandCtx,
    cmd: &Command,
    verb: dispatch::Verb,
) -> Option<serde_json::Value> {
    if verb != dispatch::Verb::QuotaEnable {
        return None;
    }
    let Some(enabled) = cmd
        .payload
        .get("enabled")
        .and_then(serde_json::Value::as_bool)
    else {
        return Some(failure_reply(&DaemonFailure::QuotaBadOptions.failure(&[])));
    };
    let saved = quota::set_enabled(&store_dir(&ctx.peers_dir), enabled);
    Some(match saved {
        Ok(()) => serde_json::json!({ "status": "ok", "enabled": enabled }),
        Err(e) => {
            tracing::warn!(
                error = format!("{e:#}"),
                "the plan quota setting was not saved"
            );
            failure_reply(&DaemonFailure::QuotaSettingNotSaved.failure(&[]))
        }
    })
}

#[cfg(test)]
mod tests;
