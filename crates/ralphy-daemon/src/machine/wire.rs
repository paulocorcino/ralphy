//! The shape of one meter entry on the wire: the frame the `machine` channel
//! sends and the golden fixture pins.

use std::collections::BTreeMap;

use ralphy_machine::{Known, Memory, Reading, Unknown};
use serde::{Deserialize, Serialize};

/// The daemon id of the machine this daemon runs on.
pub(crate) const LOCAL: &str = "local";

/// What the meter knows of one daemon, a closed set.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub(crate) enum State {
    /// Its numbers are read now.
    Live,
    /// Its daemon does not answer: no numbers, never the last ones.
    Disconnected,
    /// Its daemon has no meter.
    Unsupported,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub(crate) struct Used {
    pub(crate) used: u64,
    pub(crate) total: u64,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub(crate) struct Commit {
    pub(crate) used: u64,
    pub(crate) limit: u64,
}

/// The load of one machine. A `null` value that the system did not give has its
/// reason word in `unknown`; a part this system does not have is `null` alone.
/// An entry that is not live has no time and no numbers.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub(crate) struct Entry {
    pub(crate) daemon: String,
    pub(crate) state: State,
    pub(crate) at: Option<u64>,
    pub(crate) cpu: Option<f64>,
    pub(crate) memory: Option<Used>,
    pub(crate) commit: Option<Commit>,
    pub(crate) swap: Option<Used>,
    pub(crate) unknown: BTreeMap<String, String>,
}

impl Entry {
    pub(crate) fn from_reading(daemon: &str, reading: &Reading) -> Self {
        let mut unknown = BTreeMap::new();
        let cpu = busy_share(reading).unwrap_or_else(|why| {
            unknown.insert("cpu".to_owned(), why.to_owned());
            None
        });
        let memory = reading.memory.as_ref().map_err(|why| {
            unknown.insert("memory".to_owned(), reason(*why).to_owned());
        });
        let memory = memory.ok();
        Self {
            daemon: daemon.to_owned(),
            state: State::Live,
            at: Some(reading.at_ms),
            cpu,
            memory: memory.map(|m| Used {
                used: m.used,
                total: m.total,
            }),
            commit: memory
                .and_then(|m| m.commit)
                .map(|(used, limit)| Commit { used, limit }),
            swap: memory
                .and_then(|m| m.swap)
                .map(|(used, total)| Used { used, total }),
            unknown,
        }
    }

    /// The entry of `daemon` in a `state` that has no numbers.
    pub(crate) fn without_numbers(daemon: &str, state: State) -> Self {
        Self {
            daemon: daemon.to_owned(),
            state,
            at: None,
            cpu: None,
            memory: None,
            commit: None,
            swap: None,
            unknown: BTreeMap::new(),
        }
    }
}

/// The CPU share, or the reason word it is not known.
fn busy_share(reading: &Reading) -> Result<Option<f64>, &'static str> {
    match &reading.cpu {
        Ok(cpu) => cpu.busy.map(Some).ok_or("first_reading"),
        Err(why) => Err(reason(*why)),
    }
}

/// The share of memory in use, in percent, when both numbers are known.
pub(crate) fn memory_percent(memory: &Known<Memory>) -> Option<f64> {
    let memory = memory.as_ref().ok().filter(|m| m.total > 0)?;
    let hundredths = u128::from(memory.used) * 10_000 / u128::from(memory.total);
    let hundredths = u32::try_from(hundredths.min(10_000)).ok()?;
    Some(f64::from(hundredths) / 100.0)
}

pub(super) fn reason(why: Unknown) -> &'static str {
    match why {
        Unknown::NotAllowed => "not_allowed",
        Unknown::TimedOut => "timed_out",
        Unknown::NotSupported => "not_supported",
        Unknown::Failed => "failed",
    }
}
