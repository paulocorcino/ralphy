//! The quota read-out of Grok Build: `grok usage --json`, which calls no model
//! (ADR-0098 D2, build note of 2027-01-02).

use std::path::Path;
use std::time::Duration;

use ralphy_core::quota::{QuotaFailure, QuotaLimit, QuotaReading, QuotaWindow};

use super::{operator, Reply};

/// The length of a weekly period, in minutes.
const WEEK_MINUTES: u32 = 7 * 24 * 60;

/// The limit of the account the `grok` at `program` is signed in to, read in
/// `cwd`. The child is stopped at `limit`. Signed out, it gives no reply.
pub fn read_quota(
    program: &Path,
    cwd: &Path,
    limit: Duration,
) -> Result<QuotaReading, QuotaFailure> {
    let mut cmd = operator(program);
    cmd.args(["usage", "--json"]).current_dir(cwd);
    let out = ralphy_adapter_support::run_headless(cmd, "", limit).map_err(|e| {
        tracing::warn!("grok: the quota read-out did not run: {e:#}");
        QuotaFailure::NoAnswer
    })?;
    if out.timed_out {
        return Err(QuotaFailure::TimedOut);
    }
    if !out.exited_cleanly() {
        return Err(QuotaFailure::NoAnswer);
    }
    reading(&out.stdout)
}

fn reading(json: &str) -> Result<QuotaReading, QuotaFailure> {
    // The parse errors can quote the reply, so they are not logged.
    let reply: Reply = serde_json::from_str(json)
        .ok()
        .ok_or(QuotaFailure::Unreadable)?;
    let resets_at = match reply.resets_at.as_deref() {
        Some(text) => Some(
            ralphy_time::parse_rfc3339(text)
                .ok()
                .ok_or(QuotaFailure::Unreadable)?
                .0,
        ),
        None => None,
    };
    let (group, window, minutes) = if reply.period.as_deref() == Some("weekly") {
        (None, QuotaWindow::Weekly, Some(WEEK_MINUTES))
    } else {
        // The details show the group as the name of a window with no length.
        (Some("Plan".to_owned()), QuotaWindow::Other, None)
    };
    let limit = QuotaLimit {
        group,
        window,
        minutes,
        used_percent: reply.used_percent,
        resets_at,
    };
    Ok(QuotaReading {
        limits: vec![limit],
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    const PREMIUM: &str = include_str!("../../tests/fixtures/usage_premium.json");
    const FREE: &str = include_str!("../../tests/fixtures/usage_free_refused.json");

    fn only(json: &str) -> QuotaLimit {
        let mut limits = reading(json).expect("a reading").limits;
        assert_eq!(limits.len(), 1);
        limits.remove(0)
    }

    #[test]
    fn a_plan_with_and_without_a_period_gives_its_percent_and_reset() {
        let week = only(PREMIUM);
        assert_eq!(week.window, QuotaWindow::Weekly);
        assert!((week.used_percent - 4.268_689).abs() < 0.001);
        let reset = week.resets_at.map(ralphy_time::secs_z);
        assert_eq!(reset.as_deref(), Some("2027-01-08T16:27:39Z"));
        let free = only(FREE);
        assert_eq!((free.window, free.minutes), (QuotaWindow::Other, None));
        assert_eq!(free.group.as_deref(), Some("Plan"));
        assert!((free.used_percent - 51.5).abs() < 0.001);
    }

    #[test]
    fn a_reply_that_is_not_the_usage_gives_no_reading() {
        for text in [
            "Error: Not signed in",
            "{}",
            r#"{"usedPercent":4,"resetsAt":"soon"}"#,
        ] {
            assert_eq!(reading(text), Err(QuotaFailure::Unreadable), "{text}");
        }
    }
}
