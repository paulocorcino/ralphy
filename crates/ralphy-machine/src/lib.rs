//! The facts of the whole machine, read by native calls with no privilege and
//! no spawned process (ADR-0107 D2, D5). It holds no timer: it keeps only the
//! previous reading of each cumulative counter, so the rule that turns two
//! readings into a rate lives here once.

pub mod cgroup;
mod cpu;
pub mod disks;
pub mod gpu;
mod memory;
pub mod memory_state;
pub mod network;
pub mod owner;
pub mod parse;
pub mod ports;
pub mod processor;
pub mod services;
mod sys;
mod timed;
pub mod top;
pub mod uptime;
pub mod volumes;

use std::time::{Duration, SystemTime, UNIX_EPOCH};

pub use cpu::{Cpu, CpuSample, CpuTimes};
pub use disks::{Disk, DiskCounters, Disks};
pub use memory::{pressure, Memory, Pressure};
pub use memory_state::{Level, MemoryInputs, MemoryState, ShortOf, System};
pub use network::{Interface, InterfaceCounters, InterfaceFacts, Ipv4, Network};
pub use processor::Processor;
pub use uptime::Uptime;
pub use volumes::{Volume, Volumes};

/// A value, or why the system did not give it. Never a 0 that stands for "unknown".
pub type Known<T> = Result<T, Unknown>;

/// Why a value is unknown. The daemon maps each reason to the text a person reads.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Unknown {
    /// The system refuses it to a normal user.
    NotAllowed,
    /// The system did not answer in time: the read took longer than its time limit.
    TimedOut,
    /// This system does not have it, or the caller did not ask for it.
    NotSupported,
    /// The call failed, or its answer could not be read.
    Failed,
}

/// The parts of the machine one reading reads.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct Parts {
    pub cpu: bool,
    pub memory: bool,
}

/// One reading of the machine. A part not in its [`Parts`] is `NotSupported`.
#[derive(Debug, Clone, PartialEq)]
pub struct Reading {
    /// When it was read, in milliseconds since the Unix epoch.
    pub at_ms: u64,
    pub cpu: Known<Cpu>,
    pub memory: Known<Memory>,
}

/// What does not change while the machine runs.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Machine {
    pub logical_cpus: Known<u32>,
    /// Physical memory, in bytes.
    pub memory_total: Known<u64>,
}

/// Reads the machine and keeps the previous CPU times, so a reading after the
/// first has the busy share of the time between the two.
#[derive(Debug, Default)]
pub struct Reader {
    previous_cpu: Option<CpuSample>,
}

impl Reader {
    pub fn new() -> Self {
        Self::default()
    }

    /// Reads the parts asked for. A failed CPU read keeps the previous CPU
    /// times, so the next rate spans the time since the last good one.
    pub fn read(&mut self, parts: Parts) -> Reading {
        let cpu = if parts.cpu {
            self.read_cpu()
        } else {
            Err(Unknown::NotSupported)
        };
        let memory = if parts.memory {
            sys::memory()
        } else {
            Err(Unknown::NotSupported)
        };
        Reading {
            at_ms: now_ms(),
            cpu,
            memory,
        }
    }

    fn read_cpu(&mut self) -> Known<Cpu> {
        let now = sys::cpu()?;
        let cpu = match &self.previous_cpu {
            Some(earlier) => Cpu::between(earlier, &now),
            None => Cpu::first(&now),
        };
        self.previous_cpu = Some(now);
        Ok(cpu)
    }
}

/// The number of logical CPUs and the physical memory of this machine.
pub fn describe() -> Machine {
    sys::describe()
}

/// The growth of a cumulative counter per second between two readings
/// `elapsed` apart. A counter that went back (a reset or a new device) or no
/// time between the readings gives no rate, never a negative or a huge one.
fn per_second(earlier: u64, later: u64, elapsed: Duration) -> Option<u64> {
    let grown = later.checked_sub(earlier)?;
    let micros = elapsed.as_micros();
    if micros == 0 {
        return None;
    }
    u64::try_from(u128::from(grown) * 1_000_000 / micros).ok()
}

/// Each device of `later` with the device of the same name in `earlier`, if
/// it was there: a device is followed from one reading to the next by name.
fn with_previous<'a, T>(
    earlier: &'a [T],
    later: &'a [T],
    name: impl Fn(&T) -> &str,
) -> impl Iterator<Item = (Option<&'a T>, &'a T)> {
    later.iter().map(move |now| {
        let before = earlier.iter().find(|before| name(before) == name(now));
        (before, now)
    })
}

fn now_ms() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .ok()
        .and_then(|since| u64::try_from(since.as_millis()).ok())
        .unwrap_or(0)
}

#[cfg(test)]
mod belongs_tests;
#[cfg(test)]
mod top_tests;
