//! The line of `ralphy quota read <agent> --format json`, read with the
//! daemon's own types: the daemon links no adapter and no `ralphy-core`
//! (ADR-0098 D2, ADR-0032 §10). The shared reply `quota.read` holds this
//! reader to the line the CLI prints.

use jiff::Timestamp;
use serde::{Deserialize, Serialize};

/// The kind of window a limit counts.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub(crate) enum Window {
    FiveHour,
    Weekly,
    Other,
}

/// One limit of a quota reading.
#[derive(Debug, Clone, PartialEq)]
pub(crate) struct Limit {
    pub(crate) group: Option<String>,
    pub(crate) window: Window,
    /// The length of the window, when the reply gave one.
    pub(crate) minutes: Option<u32>,
    pub(crate) used_percent: f64,
    pub(crate) resets_at: Option<Timestamp>,
}

/// Why the CLI says a read gave no reading. It names no part of the reply.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Deserialize)]
#[serde(rename_all = "snake_case")]
pub(crate) enum CliFailure {
    NotInstalled,
    NoAnswer,
    Unreadable,
    TimedOut,
}

impl CliFailure {
    /// The word of the reason in a log line.
    pub(crate) fn word(self) -> &'static str {
        match self {
            CliFailure::NotInstalled => "not_installed",
            CliFailure::NoAnswer => "no_answer",
            CliFailure::Unreadable => "unreadable",
            CliFailure::TimedOut => "timed_out",
        }
    }
}

/// Why the CLI locked a read-out: it must not run again on this version.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub(crate) enum LockReason {
    NotLocal,
    Spent,
    Unreadable,
    TimedOut,
}

impl LockReason {
    /// The word of the reason in a log line.
    pub(crate) fn word(self) -> &'static str {
        match self {
            LockReason::NotLocal => "not_local",
            LockReason::Spent => "spent",
            LockReason::Unreadable => "unreadable",
            LockReason::TimedOut => "timed_out",
        }
    }
}

/// What one line says.
#[derive(Debug, Clone, PartialEq)]
pub(crate) enum Line {
    /// The limits the vendor CLI reported.
    Ok(Vec<Limit>),
    /// The agent has no read-out.
    None,
    /// The read gave no reading, for this reason.
    Failed(CliFailure),
    /// The read-out is locked until the CLI's version changes (D12).
    Locked {
        reason: LockReason,
        version: Option<String>,
    },
}

#[derive(Deserialize)]
struct WireLimit {
    group: Option<String>,
    window: Window,
    minutes: Option<u32>,
    used_percent: f64,
    resets_at: Option<String>,
}

#[derive(Deserialize)]
#[serde(tag = "status", rename_all = "snake_case")]
enum WireLine {
    Ok {
        agent: String,
        limits: Vec<WireLimit>,
    },
    None {
        agent: String,
    },
    Failed {
        agent: String,
        reason: CliFailure,
    },
    Locked {
        agent: String,
        reason: LockReason,
        version: Option<String>,
    },
}

/// The line in `stdout` for `agent`, or `None` when no line of it is a line
/// of that agent with readable limits. A value is never guessed (D10).
pub(crate) fn parse(stdout: &[u8], agent: &str) -> Option<Line> {
    let text = std::str::from_utf8(stdout).ok()?;
    text.lines().find_map(|line| parse_line(line.trim(), agent))
}

fn parse_line(line: &str, agent: &str) -> Option<Line> {
    let wire: WireLine = serde_json::from_str(line).ok()?;
    match wire {
        WireLine::Ok { agent: of, limits } if of == agent => limits
            .into_iter()
            .map(limit)
            .collect::<Option<_>>()
            .map(Line::Ok),
        WireLine::None { agent: of } if of == agent => Some(Line::None),
        WireLine::Failed { agent: of, reason } if of == agent => Some(Line::Failed(reason)),
        WireLine::Locked {
            agent: of,
            reason,
            version,
        } if of == agent => Some(Line::Locked { reason, version }),
        WireLine::Ok { .. }
        | WireLine::None { .. }
        | WireLine::Failed { .. }
        | WireLine::Locked { .. } => None,
    }
}

/// A limit whose percent is a number from 0 up and whose reset is a time.
fn limit(wire: WireLimit) -> Option<Limit> {
    if !wire.used_percent.is_finite() || wire.used_percent < 0.0 {
        return None;
    }
    let resets_at = match wire.resets_at.as_deref() {
        Some(text) => Some(ralphy_time::parse_rfc3339(text).ok()?.0),
        None => None,
    };
    Some(Limit {
        group: wire.group,
        window: wire.window,
        minutes: wire.minutes,
        used_percent: wire.used_percent,
        resets_at,
    })
}
