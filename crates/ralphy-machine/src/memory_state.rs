//! The memory state of a machine: how short of memory it is, and what is
//! short (ADR-0107 D9). A level is entered at its limit and left 5 points
//! past it, on the resource it was entered on. Shares are in hundredths of a
//! percent, so the limits compare as integers.

use crate::{Known, Memory, Pressure};

/// The 5 points between entering a level and leaving it.
const HYSTERESIS: u64 = 500;

/// How short of memory the machine is, in order.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub enum Level {
    Normal,
    Low,
    Short,
}

/// The resource that runs short.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ShortOf {
    Physical,
    Commit,
    Swap,
}

/// The memory state: a level and, when it is not normal, what is short.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct MemoryState {
    pub level: Level,
    pub short_of: Option<ShortOf>,
}

/// The system whose table applies.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum System {
    Windows,
    Linux,
    Macos,
}

/// What the state is computed from: a memory reading and the pressure signal.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct MemoryInputs {
    pub system: System,
    pub memory: Memory,
    pub pressure: Known<Pressure>,
}

impl MemoryState {
    const NORMAL: Self = Self {
        level: Level::Normal,
        short_of: None,
    };

    fn of(level: Level, short_of: ShortOf) -> Self {
        Self {
            level,
            short_of: Some(short_of),
        }
    }

    /// Whether `previous` holds `level` on `resource`: it was at that level or
    /// above, short of the same resource.
    fn holds(previous: Option<Self>, level: Level, resource: ShortOf) -> bool {
        previous.is_some_and(|state| state.level >= level && state.short_of == Some(resource))
    }
}

impl System {
    /// The system this build runs on.
    pub const THIS: Self = if cfg!(windows) {
        Self::Windows
    } else if cfg!(target_os = "macos") {
        Self::Macos
    } else {
        Self::Linux
    };
}

impl MemoryInputs {
    /// The inputs of this machine: `memory` from a reading, and the pressure
    /// signal read now.
    pub fn read(memory: Memory) -> Self {
        Self {
            system: System::THIS,
            memory,
            pressure: crate::pressure(),
        }
    }

    /// The state after `previous`. `None` when the inputs cannot give one: a
    /// total of 0 bytes, no commit on Windows, no pressure level on macOS.
    pub fn state(&self, previous: Option<MemoryState>) -> Option<MemoryState> {
        if self.memory.total == 0 {
            return None;
        }
        match self.system {
            System::Windows => windows(&self.memory, self.pressure, previous),
            System::Linux => linux(&self.memory, previous),
            System::Macos => macos(self.pressure),
        }
    }
}

/// Low: the low-memory notification, or commit at 90 % of its limit. Short:
/// commit at 95 %, or available physical memory under 5 %. An unreadable
/// notification counts as not set: commit and physical memory still decide.
fn windows(
    memory: &Memory,
    pressure: Known<Pressure>,
    previous: Option<MemoryState>,
) -> Option<MemoryState> {
    let (commit_used, commit_limit) = memory.commit?;
    let commit = hundredths(commit_used, commit_limit)?;
    let available = hundredths(memory.total.saturating_sub(memory.used), memory.total)?;
    let holds = |level, resource| MemoryState::holds(previous, level, resource);
    let state = if over(commit, 9_500, holds(Level::Short, ShortOf::Commit)) {
        MemoryState::of(Level::Short, ShortOf::Commit)
    } else if under(available, 500, holds(Level::Short, ShortOf::Physical)) {
        MemoryState::of(Level::Short, ShortOf::Physical)
    } else if over(commit, 9_000, holds(Level::Low, ShortOf::Commit)) {
        MemoryState::of(Level::Low, ShortOf::Commit)
    } else if matches!(pressure, Ok(Pressure::Warn | Pressure::Critical)) {
        MemoryState::of(Level::Low, ShortOf::Physical)
    } else {
        MemoryState::NORMAL
    };
    Some(state)
}

/// Available memory and free swap together: low under 10 % of memory, short
/// under 5 %.
fn linux(memory: &Memory, previous: Option<MemoryState>) -> Option<MemoryState> {
    let free_swap = memory
        .swap
        .map_or(0, |(used, total)| total.saturating_sub(used));
    let available = memory
        .total
        .saturating_sub(memory.used)
        .saturating_add(free_swap);
    let share = hundredths(available, memory.total)?;
    let held = |level| previous.is_some_and(|state| state.level >= level);
    let (level, limit) = if under(share, 500, held(Level::Short)) {
        (Level::Short, 500)
    } else if under(share, 1_000, held(Level::Low)) {
        (Level::Low, 1_000)
    } else {
        return Some(MemoryState::NORMAL);
    };
    Some(MemoryState::of(level, spent(memory.swap, limit)))
}

/// Swap is what is short when there is swap and its free part is under the
/// level's limit; else physical memory is.
fn spent(swap: Option<(u64, u64)>, limit: u64) -> ShortOf {
    let free = swap.and_then(|(used, total)| hundredths(total.saturating_sub(used), total));
    if free.is_some_and(|free| free < limit) {
        ShortOf::Swap
    } else {
        ShortOf::Physical
    }
}

/// The system's own levels. The pressure level is about physical memory.
fn macos(pressure: Known<Pressure>) -> Option<MemoryState> {
    match pressure.ok()? {
        Pressure::Normal => Some(MemoryState::NORMAL),
        Pressure::Warn => Some(MemoryState::of(Level::Low, ShortOf::Physical)),
        Pressure::Critical => Some(MemoryState::of(Level::Short, ShortOf::Physical)),
    }
}

/// `part` of `whole` in hundredths of a percent; `None` when `whole` is 0.
fn hundredths(part: u64, whole: u64) -> Option<u64> {
    let share = u128::from(part) * 10_000 / u128::from(whole).max(1);
    u64::try_from(share).ok().filter(|_| whole > 0)
}

/// A share that enters at `limit` and, when `held`, stays until 5 points under it.
fn over(share: u64, limit: u64, held: bool) -> bool {
    share >= limit || (held && share >= limit - HYSTERESIS)
}

/// A share that enters under `limit` and, when `held`, stays until 5 points over it.
fn under(share: u64, limit: u64, held: bool) -> bool {
    share < limit || (held && share < limit + HYSTERESIS)
}

#[cfg(test)]
mod tests;
