//! When a quota read of one agent is due (ADR-0098 D4, D5, and the schedule of
//! its build note): a pure function of the clock and the facts of the agent.

use jiff::{SignedDuration, Timestamp};

/// With interest, a reading this old is read again.
pub(crate) const READ_EVERY: SignedDuration = SignedDuration::from_mins(15);

/// When interest returns, a reading older than this is read at once.
pub(crate) const RETURN_AFTER: SignedDuration = SignedDuration::from_mins(5);

/// The wait after one failure is this, doubled for each failure in a row.
const FAILED_WAIT_BASE: SignedDuration = SignedDuration::from_mins(15);

/// The longest wait after failures.
const FAILED_WAIT_MAX: SignedDuration = SignedDuration::from_hours(4);

/// Whether anyone wants the quota of an agent at this tick.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Interest {
    /// No page asked lately and no console of the agent runs.
    None,
    /// There was interest at the tick before too.
    Continued,
    /// There was none at the tick before.
    Returned,
}

/// The failed reads of an agent since its last good one.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub(crate) struct Failures {
    /// How many reads in a row failed.
    pub(crate) count: u32,
    /// When the last of them ended.
    pub(crate) last_at: Option<Timestamp>,
}

/// What the schedule knows of one agent.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) struct Facts {
    pub(crate) interest: Interest,
    /// When the last good reading was taken.
    pub(crate) last_reading: Option<Timestamp>,
    pub(crate) failures: Failures,
    /// A read of the agent runs now.
    pub(crate) in_flight: bool,
}

/// The wait before the next read after `count` failures in a row:
/// 15 minutes × 2^count, at most 4 hours.
pub(crate) fn failed_wait(count: u32) -> SignedDuration {
    let doubled = 2_i32
        .checked_pow(count)
        .and_then(|factor| FAILED_WAIT_BASE.checked_mul(factor));
    doubled.map_or(FAILED_WAIT_MAX, |wait| wait.min(FAILED_WAIT_MAX))
}

/// Whether a read of the agent with `facts` starts at `now`.
pub(crate) fn due(now: Timestamp, facts: Facts) -> bool {
    if facts.in_flight || facts.interest == Interest::None {
        return false;
    }
    if let Some(failed_at) = facts.failures.last_at.filter(|_| facts.failures.count > 0) {
        return now.duration_since(failed_at) >= failed_wait(facts.failures.count);
    }
    let Some(taken_at) = facts.last_reading else {
        return true;
    };
    let age = now.duration_since(taken_at);
    match facts.interest {
        Interest::Returned => age > RETURN_AFTER,
        Interest::Continued => age >= READ_EVERY,
        Interest::None => false,
    }
}
