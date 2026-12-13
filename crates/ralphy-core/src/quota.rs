//! The **quota reading**: the limits of a vendor's plan quota, in a form that
//! names no vendor (ADR-0098 D2). An adapter returns it, the CLI prints it, and
//! the daemon reads the printed JSON with its own types.
//!
//! A reading holds only percentages, reset times, window lengths and group
//! names: no token, account id or other text of a vendor reply (D9, D14).

use ralphy_time::Timestamp;
use serde::{Deserialize, Serialize};

/// The limits one read-out reported.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct QuotaReading {
    /// Every limit of the reply, in the order of the reply.
    pub limits: Vec<QuotaLimit>,
}

/// One limit of a plan quota: how much of one window is used.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(into = "WireLimit", try_from = "WireLimit")]
pub struct QuotaLimit {
    /// The group of models the limit counts, when the vendor has several.
    pub group: Option<String>,
    /// The kind of window, known by its length or name (D17).
    pub window: QuotaWindow,
    /// The length of the window in minutes, when the reply gives one.
    pub minutes: Option<u32>,
    /// The used part of the window, from 0 to 100.
    pub used_percent: f64,
    /// When the window starts again.
    pub resets_at: Option<Timestamp>,
}

/// The kind of window a limit counts.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum QuotaWindow {
    /// The window of 5 hours.
    FiveHour,
    /// The window of 7 days.
    Weekly,
    /// Any other window; its length is in [`QuotaLimit::minutes`].
    Other,
}

/// Why a read-out gave no reading. The text names no part of the reply (D10).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, thiserror::Error)]
#[serde(rename_all = "snake_case")]
pub enum QuotaFailure {
    /// The vendor CLI could not be started.
    #[error("the vendor CLI is not installed")]
    NotInstalled,
    /// The vendor CLI ended or broke the exchange before it answered.
    #[error("the vendor CLI gave no answer")]
    NoAnswer,
    /// The answer was not the quota read-out.
    #[error("the answer of the vendor CLI could not be read")]
    Unreadable,
    /// The vendor CLI did not answer in time and was stopped.
    #[error("the vendor CLI did not answer in time")]
    TimedOut,
    /// The read-out may cost a paid call, so it must not run again until the
    /// version of the vendor CLI changes (D12).
    #[error("the quota read-out is locked: {0}")]
    Locked(LockReason),
}

/// Why a read-out is locked (D12).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, thiserror::Error)]
#[serde(rename_all = "snake_case")]
pub enum LockReason {
    /// The answer was not marked as the local quota command.
    #[error("the answer was not the local quota command")]
    NotLocal,
    /// The answer reported a turn, a token or a cost.
    #[error("the answer reported a paid call")]
    Spent,
    /// The answer could not be read.
    #[error("the answer could not be read")]
    Unreadable,
    /// The vendor CLI did not answer in time and was stopped.
    #[error("the vendor CLI did not answer in time")]
    TimedOut,
}

impl QuotaLimit {
    /// The reset time to show for a read-out called at `called_at`: none for a
    /// limit with no use, and none that is not later than the call (D18).
    pub fn shown_reset(&self, called_at: Timestamp) -> Option<Timestamp> {
        if self.used_percent <= 0.0 {
            return None;
        }
        self.resets_at.filter(|at| *at > called_at)
    }
}

/// A [`QuotaLimit`] in the JSON of `ralphy quota read`, which the daemon
/// reads: `resets_at` is `2026-12-17T10:00:00Z` or `null`.
#[derive(Serialize, Deserialize)]
struct WireLimit {
    group: Option<String>,
    window: QuotaWindow,
    minutes: Option<u32>,
    used_percent: f64,
    resets_at: Option<String>,
}

impl From<QuotaLimit> for WireLimit {
    fn from(limit: QuotaLimit) -> Self {
        Self {
            group: limit.group,
            window: limit.window,
            minutes: limit.minutes,
            used_percent: limit.used_percent,
            resets_at: limit.resets_at.map(ralphy_time::secs_z),
        }
    }
}

impl TryFrom<WireLimit> for QuotaLimit {
    type Error = ralphy_time::ParseError;

    fn try_from(wire: WireLimit) -> Result<Self, Self::Error> {
        let resets_at = wire.resets_at.as_deref().map(ralphy_time::parse_rfc3339);
        Ok(Self {
            group: wire.group,
            window: wire.window,
            minutes: wire.minutes,
            used_percent: wire.used_percent,
            resets_at: resets_at.transpose()?.map(|(at, _)| at),
        })
    }
}

#[cfg(test)]
mod tests;
