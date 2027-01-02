//! How much of the plan is used, from `grok usage --json`, which calls no model
//! (ADR-0114 D10).

use std::path::Path;
use std::process::{Command, Stdio};
use std::time::Duration;

use ralphy_core::ResetAt;
use serde::Deserialize;

use crate::command::Install;

mod quota;
pub use quota::read_quota;

/// How long the read-out may take.
const READ_LIMIT: Duration = Duration::from_secs(30);

/// The part of the reply that is read.
#[derive(Debug, Deserialize)]
#[serde(rename_all = "camelCase")]
struct Reply {
    used_percent: f64,
    resets_at: Option<String>,
    /// `weekly` on Premium; the Free plan gives `null`.
    period: Option<String>,
}

/// A plan with nothing left, and when it starts again.
#[derive(Debug, PartialEq, Eq)]
pub(crate) struct UsedUp {
    pub(crate) reset: Option<ResetAt>,
}

/// Read the plan of the account. `None` when some of it is left, or when the
/// read-out fails: a broken read-out does not stop a queue.
pub(crate) fn used_up(install: &Install, cwd: &Path) -> Option<UsedUp> {
    read(crate::command::isolated(install, cwd))
}

/// When the plan of a console that reached its limit starts again, read with
/// the operator's own setup. `None` when the vendor does not say it.
pub fn console_reset() -> Option<ResetAt> {
    read(operator(&ralphy_proc_util::grok::locate_grok()?))?.reset
}

/// `grok` with the operator's own setup, the account of their consoles.
fn operator(program: &Path) -> Command {
    let mut cmd = Command::new(program);
    cmd.env("GROK_DISABLE_AUTOUPDATER", "1")
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped());
    cmd
}

fn read(mut cmd: Command) -> Option<UsedUp> {
    cmd.args(["usage", "--json"]);
    let out = match ralphy_adapter_support::run_headless(cmd, "", READ_LIMIT) {
        Ok(out) => out.stdout,
        Err(e) => {
            tracing::warn!("grok: the plan usage could not be read: {e:#}");
            return None;
        }
    };
    judge(&out).unwrap_or_else(|e| {
        tracing::warn!("grok: the plan usage could not be read: {e}");
        None
    })
}

fn judge(json: &str) -> serde_json::Result<Option<UsedUp>> {
    let reply: Reply = serde_json::from_str(json)?;
    if reply.used_percent < 100.0 {
        return Ok(None);
    }
    let reset = reply.resets_at.map(|text| {
        let at = ralphy_time::parse_rfc3339(&text).ok().map(|(at, _)| at);
        ResetAt { text, at }
    });
    Ok(Some(UsedUp { reset }))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn reply(percent: &str) -> String {
        format!(
            r#"{{"status":"ok","plan":"Premium","period":"weekly","usedPercent":{percent},
                "resetsAt":"2027-01-08T16:27:39Z","payAsYouGo":{{"mode":"unlimited"}}}}"#
        )
    }

    #[test]
    fn only_a_plan_at_100_percent_is_used_up() {
        assert_eq!(judge(&reply("99.9")).expect("a reply"), None);
        let end = judge(&reply("100")).expect("a reply").expect("used up");
        let reset = end.reset.expect("a reset");
        assert_eq!(reset.text, "2027-01-08T16:27:39Z");
        assert!(reset.at.is_some(), "the run clock needs the instant");
        let free = include_str!("../tests/fixtures/usage_free_refused.json");
        assert_eq!(judge(free).expect("a plan with no period"), None);
        assert!(judge("Error: Not signed in").is_err());
    }
}
