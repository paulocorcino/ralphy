//! What the quota route shows of one agent's last reading: the rules of
//! ADR-0098 D8 (age and past resets), D15 (the number of the ring) and D16
//! (the 5-hour mark). The page only draws what this gives.

use std::cmp::Ordering;

use jiff::{SignedDuration, Timestamp};
use serde::{Deserialize, Serialize};

use super::reading::{Limit, Window};

/// A reading is shown this long after it was taken (D8).
pub(crate) const SHOWN_FOR: SignedDuration = SignedDuration::from_mins(45);

/// The length of a 5-hour window, when the reply gave none.
const FIVE_HOUR_MINUTES: u32 = 5 * 60;

/// The length of a weekly window, when the reply gave none.
const WEEKLY_MINUTES: u32 = 7 * 24 * 60;

/// A good reading: its limits and when it was taken.
#[derive(Debug, Clone, PartialEq)]
pub(crate) struct Reading {
    pub(crate) taken_at: Timestamp,
    pub(crate) limits: Vec<Limit>,
    /// When the vendor last refused a call for a usage limit, while it holds.
    pub(crate) refused: Option<Timestamp>,
}

/// The `reading` of one agent in the reply of the quota route.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub(crate) struct Shown {
    pub(crate) taken_at: String,
    pub(crate) ring: Ring,
    pub(crate) limits: Vec<ShownLimit>,
    /// The vendor refuses calls now, whatever the percent says. A peer of an
    /// older build sends no such field.
    #[serde(default)]
    pub(crate) refused: bool,
}

/// The number on the ring and its 5-hour mark.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub(crate) struct Ring {
    /// The used percent, cut to a whole number from 0 to 100, so the ring
    /// reads 100 only for a window that is spent.
    pub(crate) percent: u8,
    /// The 5-hour window of the ring's group is spent (D16).
    pub(crate) five_hour_full: bool,
    pub(crate) group: Option<String>,
}

/// One limit in the reply, in the shape of the line of `ralphy quota read`.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub(crate) struct ShownLimit {
    pub(crate) group: Option<String>,
    pub(crate) window: Window,
    pub(crate) minutes: Option<u32>,
    pub(crate) used_percent: f64,
    pub(crate) resets_at: Option<String>,
}

/// What `reading` shows at `now`: nothing when it is older than
/// [`SHOWN_FOR`] or when no window is left. A window past its reset is
/// dropped, never shown as 0 % (D8).
pub(crate) fn fold(reading: &Reading, now: Timestamp) -> Option<Shown> {
    if now.duration_since(reading.taken_at) > SHOWN_FOR {
        return None;
    }
    let limits: Vec<&Limit> = reading
        .limits
        .iter()
        .filter(|limit| limit.resets_at.is_none_or(|at| at > now))
        .collect();
    let on_ring = ring_limit(&limits)?;
    let ring = Ring {
        percent: whole_percent(on_ring.used_percent),
        five_hour_full: five_hour_full(&limits, on_ring.group.as_deref()),
        group: on_ring.group.clone(),
    };
    Some(Shown {
        taken_at: ralphy_time::secs_z(reading.taken_at),
        ring,
        limits: limits.into_iter().map(shown_limit).collect(),
        refused: reading.refused.is_some(),
    })
}

/// The limit on the ring (D15): the highest weekly one; with none, the
/// highest of the longest windows.
fn ring_limit<'a>(limits: &[&'a Limit]) -> Option<&'a Limit> {
    let weekly = limits
        .iter()
        .copied()
        .filter(|l| l.window == Window::Weekly);
    if let Some(highest) = highest(weekly) {
        return Some(highest);
    }
    let longest = limits.iter().map(|l| length(l)).max()?;
    highest(limits.iter().copied().filter(|l| length(l) == longest))
}

/// The first of the limits with the highest used percent.
fn highest<'a>(limits: impl Iterator<Item = &'a Limit>) -> Option<&'a Limit> {
    limits.fold(None, |best: Option<&Limit>, limit| match best {
        Some(b) if b.used_percent.total_cmp(&limit.used_percent) != Ordering::Less => Some(b),
        _ => Some(limit),
    })
}

/// The length of a window in minutes; 0 when neither the reply nor the kind
/// of window gives one.
fn length(limit: &Limit) -> u32 {
    let by_kind = match limit.window {
        Window::FiveHour => FIVE_HOUR_MINUTES,
        Window::Weekly => WEEKLY_MINUTES,
        Window::Other => 0,
    };
    limit.minutes.unwrap_or(by_kind)
}

/// Whether the 5-hour window of `group` is spent. Another group's is not.
fn five_hour_full(limits: &[&Limit], group: Option<&str>) -> bool {
    limits.iter().any(|l| {
        l.window == Window::FiveHour && l.group.as_deref() == group && l.used_percent >= 100.0
    })
}

/// `percent` cut to a whole number from 0 to 100.
fn whole_percent(percent: f64) -> u8 {
    let clamped = percent.clamp(0.0, 100.0).floor();
    (0..=100_u8)
        .rev()
        .find(|p| f64::from(*p) <= clamped)
        .unwrap_or(0)
}

fn shown_limit(limit: &Limit) -> ShownLimit {
    ShownLimit {
        group: limit.group.clone(),
        window: limit.window,
        minutes: limit.minutes,
        used_percent: limit.used_percent,
        resets_at: limit.resets_at.map(ralphy_time::secs_z),
    }
}
