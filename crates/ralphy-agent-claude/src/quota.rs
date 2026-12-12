//! The quota read-out of Claude: `claude -p /usage` answers from the CLI with
//! no model call (ADR-0098 D11). A reply that may have cost a paid call, and
//! every other failure after the start, locks the read-out (D12).

use std::io::Read;
use std::path::Path;
use std::process::{Child, Command, Stdio};
use std::sync::mpsc::{self, RecvTimeoutError};
use std::sync::LazyLock;
use std::time::{Duration, Instant};

use jiff::civil::Date;
use jiff::tz::TimeZone;
use jiff::{SignedDuration, Timestamp};
use ralphy_core::quota::{LockReason, QuotaFailure, QuotaLimit, QuotaReading, QuotaWindow};
use regex::Regex;
use serde::Deserialize;

/// The arguments of the read-out (D11): no tool, no MCP server, one turn at
/// most and a budget of one cent, so a wrong call costs little.
const ARGS: [&str; 15] = [
    "-p",
    "/usage",
    "--safe-mode",
    "--model",
    "haiku",
    "--tools",
    "",
    "--strict-mcp-config",
    "--max-turns",
    "1",
    "--max-budget-usd",
    "0.01",
    "--no-session-persistence",
    "--output-format",
    "json",
];

/// The length of the weekly window, in minutes.
const WEEK_MINUTES: u32 = 10_080;

/// The most of the reply that is read. A reply holds a few kilobytes; a longer
/// one is unreadable.
const MAX_REPLY_BYTES: u64 = 1024 * 1024;

/// The start of a weekly limit line, before its group.
const WEEKLY_PREFIX: &str = "Current week (";

/// The separator between the parts of a limit line (U+00B7).
const PART_SEPARATOR: &str = " \u{b7} ";

/// A reset text such as `Dec 17, 12pm (America/New_York)` or `Dec 18, 9:30am (UTC)`.
static RESET: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(r"^([A-Z][a-z]{2}) (\d{1,2}), (\d{1,2})(?::(\d{2}))?([ap]m) \(([^)]+)\)$")
        .expect("the reset pattern is a valid regex")
});

/// The limits of the account the `claude` at `program` is logged in to, read in
/// `cwd`. The child is stopped at `limit`.
pub fn read_quota(
    program: &Path,
    cwd: &Path,
    limit: Duration,
) -> Result<QuotaReading, QuotaFailure> {
    let mut child = spawn(program, cwd)?;
    let reply = collect(&mut child, Instant::now() + limit);
    end(&mut child);
    reading_from_reply(&reply?, Timestamp::now())
}

/// A start that fails ran nothing, so it cannot have cost a call: no lock.
fn spawn(program: &Path, cwd: &Path) -> Result<Child, QuotaFailure> {
    let mut cmd = Command::new(program);
    cmd.args(ARGS)
        .current_dir(cwd)
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::null());
    ralphy_proc_util::no_window(&mut cmd);
    ralphy_proc_util::own_process_group(&mut cmd);
    cmd.spawn().map_err(|e| {
        tracing::warn!("claude: the quota read-out did not start: {e}");
        QuotaFailure::NotInstalled
    })
}

fn locked(reason: LockReason) -> QuotaFailure {
    tracing::warn!("claude: the quota read-out is locked: {reason}");
    QuotaFailure::Locked(reason)
}

/// The whole stdout of the child, read on a thread so the wait ends at the
/// deadline.
fn collect(child: &mut Child, deadline: Instant) -> Result<String, QuotaFailure> {
    let Some(stdout) = child.stdout.take() else {
        return Err(locked(LockReason::Unreadable));
    };
    let (tx, rx) = mpsc::channel();
    std::thread::spawn(move || {
        let mut bytes = Vec::new();
        let read = stdout.take(MAX_REPLY_BYTES + 1).read_to_end(&mut bytes);
        // The receiver is gone after a timeout; nothing reads the reply then.
        if tx.send(read.map(|_| bytes)).is_err() {
            tracing::debug!("claude: the quota reply came after the read-out ended");
        }
    });
    let left = deadline.saturating_duration_since(Instant::now());
    match rx.recv_timeout(left) {
        Ok(Ok(bytes)) => reply_text(bytes),
        Ok(Err(e)) => {
            tracing::warn!("claude: the quota reply could not be read: {e}");
            Err(locked(LockReason::Unreadable))
        }
        Err(RecvTimeoutError::Timeout) => Err(locked(LockReason::TimedOut)),
        Err(RecvTimeoutError::Disconnected) => Err(locked(LockReason::Unreadable)),
    }
}

fn reply_text(bytes: Vec<u8>) -> Result<String, QuotaFailure> {
    if u64::try_from(bytes.len()).map_or(true, |n| n > MAX_REPLY_BYTES) {
        return Err(locked(LockReason::Unreadable));
    }
    String::from_utf8(bytes).map_err(|_not_utf8| locked(LockReason::Unreadable))
}

/// Reaps a child that has ended, and stops the tree of one that still runs.
fn end(child: &mut Child) {
    match child.try_wait() {
        Ok(Some(_)) => {}
        Ok(None) => ralphy_proc_util::kill_tree(child),
        Err(e) => {
            tracing::debug!("claude: the quota read-out could not check its child: {e}");
            ralphy_proc_util::kill_tree(child);
        }
    }
}

/// The reading in a reply read at `now`. The reply is checked before its text
/// is read, and only the limit lines are kept (D12, D14).
fn reading_from_reply(text: &str, now: Timestamp) -> Result<QuotaReading, QuotaFailure> {
    // The parse error quotes the reply, so it is dropped (D10).
    let reply: Reply =
        serde_json::from_str(text).map_err(|_quotes_the_reply| locked(LockReason::Unreadable))?;
    check_safe(&reply)?;
    let limits = reply
        .result
        .lines()
        .filter_map(|line| line.strip_prefix(WEEKLY_PREFIX))
        .map(|rest| weekly_limit(rest, now).ok_or_else(|| locked(LockReason::Unreadable)))
        .collect::<Result<Vec<_>, _>>()?;
    if limits.is_empty() {
        return Err(locked(LockReason::Unreadable));
    }
    Ok(QuotaReading { limits })
}

fn check_safe(reply: &Reply) -> Result<(), QuotaFailure> {
    if reply.local_command.as_deref() != Some("usage") {
        return Err(locked(LockReason::NotLocal));
    }
    if reply.num_turns > 0 || reply.total_cost_usd > 0.0 || reply.usage.any() {
        return Err(locked(LockReason::Spent));
    }
    Ok(())
}

/// One weekly line after its prefix:
/// `all models): 21% used · day 2 of 7 · resets Dec 17, 12pm (America/New_York)`.
fn weekly_limit(rest: &str, now: Timestamp) -> Option<QuotaLimit> {
    let (group, tail) = rest.split_once("): ")?;
    let mut parts = tail.split(PART_SEPARATOR);
    let used_percent = parts.next()?.strip_suffix("% used")?.parse::<f64>().ok()?;
    if !(0.0..=100.0).contains(&used_percent) {
        return None;
    }
    let resets_at = match parts.find_map(|part| part.strip_prefix("resets ")) {
        Some(text) => Some(reset_at(text, now)?),
        None => None,
    };
    Some(QuotaLimit {
        group: Some(group.to_owned()),
        window: QuotaWindow::Weekly,
        minutes: Some(WEEK_MINUTES),
        used_percent,
        resets_at,
    })
}

/// The instant a reset text names. The text has no year: it is the year of
/// `now` in the zone of the text, or the next one when that date is more than
/// a day before `now`.
fn reset_at(text: &str, now: Timestamp) -> Option<Timestamp> {
    let caps = RESET.captures(text)?;
    let part = |i: usize| caps.get(i).map(|m| m.as_str());
    let month = month_number(part(1)?)?;
    let day: i8 = part(2)?.parse().ok()?;
    let hour = hour_24(part(3)?.parse().ok()?, part(5)? == "pm")?;
    let minute: i8 = part(4).map_or(Ok(0), str::parse).ok()?;
    let zone = TimeZone::get(part(6)?).ok()?;
    let year = now.to_zoned_datetime(zone.clone()).year();
    let at = |year: i16| -> Option<Timestamp> {
        let local = Date::new(year, month, day).ok()?.at(hour, minute, 0, 0);
        zone.to_ambiguous_timestamp(local).compatible().ok()
    };
    let this_year = at(year)?;
    if this_year < now.checked_sub(SignedDuration::from_hours(24)).ok()? {
        return at(year.checked_add(1)?);
    }
    Some(this_year)
}

fn hour_24(hour: i8, pm: bool) -> Option<i8> {
    if !(1..=12).contains(&hour) {
        return None;
    }
    Some(hour % 12 + if pm { 12 } else { 0 })
}

fn month_number(name: &str) -> Option<i8> {
    const MONTHS: [&str; 12] = [
        "Jan", "Feb", "Mar", "Apr", "May", "Jun", "Jul", "Aug", "Sep", "Oct", "Nov", "Dec",
    ];
    let index = MONTHS.iter().position(|m| *m == name)?;
    i8::try_from(index + 1).ok()
}

/// The fields of a reply that the read-out reads; every other field is dropped.
#[derive(Deserialize)]
struct Reply {
    local_command: Option<String>,
    num_turns: u64,
    total_cost_usd: f64,
    usage: Tokens,
    result: String,
}

/// The token counts of a reply; the read-out needs every one to be 0.
#[derive(Deserialize)]
struct Tokens {
    #[serde(rename = "input_tokens")]
    input: u64,
    #[serde(rename = "output_tokens")]
    output: u64,
    #[serde(rename = "cache_creation_input_tokens")]
    cache_creation: u64,
    #[serde(rename = "cache_read_input_tokens")]
    cache_read: u64,
}

impl Tokens {
    fn any(&self) -> bool {
        [
            self.input,
            self.output,
            self.cache_creation,
            self.cache_read,
        ]
        .iter()
        .any(|n| *n > 0)
    }
}

#[cfg(test)]
mod tests;
