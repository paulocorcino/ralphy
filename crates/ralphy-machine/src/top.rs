//! The heaviest processes of the machine (ADR-0107 D4, D6): two process tables
//! read some time apart give each process its share of the CPU of the whole
//! machine and its I/O per second. A process is followed from one table to the
//! next by its pid and its start time, so a reused pid is a new process.

use std::cmp::Ordering;
use std::collections::HashMap;
use std::time::Duration;

use crate::{per_second, Known, Unknown};

/// What the heaviest processes are sorted by, a closed set.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum Sort {
    Cpu,
    Memory,
    Io,
}

impl Sort {
    pub const ALL: [Sort; 3] = [Sort::Cpu, Sort::Memory, Sort::Io];

    /// The sort a word names; `None` for a word it does not know.
    pub fn named(word: &str) -> Option<Sort> {
        match word {
            "cpu" => Some(Sort::Cpu),
            "memory" => Some(Sort::Memory),
            "io" => Some(Sort::Io),
            _ => None,
        }
    }

    pub fn word(self) -> &'static str {
        match self {
            Sort::Cpu => "cpu",
            Sort::Memory => "memory",
            Sort::Io => "io",
        }
    }
}

/// One process of a table. Each `None` is a fact the system did not give.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Process {
    pub pid: u32,
    /// When it started, in the platform's own unit; with the pid it names one process.
    pub start: Option<u64>,
    pub name: Option<String>,
    /// User and kernel CPU time, in milliseconds.
    pub cpu_ms: Option<u64>,
    /// Resident memory, in bytes.
    pub memory: Option<u64>,
    /// Bytes read and written since it started.
    pub io_bytes: Option<u64>,
}

/// One process of the later table with its rates.
#[derive(Debug, Clone, PartialEq)]
pub struct Ranked {
    pub pid: u32,
    pub start: Option<u64>,
    pub name: Option<String>,
    /// Percent of the CPU time of the whole machine, at most 100; `Ok(None)`
    /// when the earlier table did not have the process.
    pub cpu: Known<Option<f64>>,
    /// Resident memory, in bytes.
    pub memory: Known<u64>,
    /// Bytes read and written per second; `Ok(None)` when the earlier table
    /// did not have the process.
    pub io: Known<Option<u64>>,
}

/// Each process of `now` with its rates, as [`rated`] gives them, the heaviest
/// by `sort` first. A value the system did not give sorts last.
pub fn rank(
    previous: &[Process],
    now: &[Process],
    elapsed: Duration,
    cpus: u32,
    sort: Sort,
) -> Vec<Ranked> {
    let mut ranked = rated(previous, now, elapsed, cpus);
    ranked.sort_by(|a, b| heavier_first(sort, a, b));
    ranked
}

/// How many processes have no value for `sort`, because the system does not
/// let this account read it: one of them can be heavier than every known one.
pub fn not_ranked(processes: &[Process], sort: Sort) -> usize {
    let refused = |p: &&Process| match sort {
        Sort::Cpu => p.cpu_ms.is_none(),
        Sort::Memory => p.memory.is_none(),
        Sort::Io => p.io_bytes.is_none(),
    };
    processes.iter().filter(refused).count()
}

/// Each process of `now` with its rates since `previous`, read `elapsed`
/// earlier on a machine of `cpus` logical CPUs.
pub fn rated(previous: &[Process], now: &[Process], elapsed: Duration, cpus: u32) -> Vec<Ranked> {
    let earlier: HashMap<(u32, u64), &Process> = previous
        .iter()
        .filter_map(|p| Some(((p.pid, p.start?), p)))
        .collect();
    now.iter()
        .map(|p| {
            let before = p
                .start
                .and_then(|start| earlier.get(&(p.pid, start)).copied());
            rates(p, before, elapsed, cpus)
        })
        .collect()
}

fn rates(now: &Process, before: Option<&Process>, elapsed: Duration, cpus: u32) -> Ranked {
    let known = |value: Option<u64>| value.ok_or(Unknown::NotAllowed);
    let cpu = between(
        now,
        before,
        |p| p.cpu_ms,
        |earlier, later| cpu_share(earlier, later, elapsed, cpus),
    );
    let io = between(
        now,
        before,
        |p| p.io_bytes,
        |earlier, later| Ok(per_second(earlier, later, elapsed)),
    );
    Ranked {
        pid: now.pid,
        start: now.start,
        name: now.name.clone(),
        cpu,
        memory: known(now.memory),
        io,
    }
}

/// The rate of the `counter` of a process: unknown when the system did not
/// give it now or before, `Ok(None)` when the earlier table did not have the process.
fn between<T>(
    now: &Process,
    before: Option<&Process>,
    counter: impl Fn(&Process) -> Option<u64>,
    rate: impl Fn(u64, u64) -> Known<Option<T>>,
) -> Known<Option<T>> {
    let later = counter(now).ok_or(Unknown::NotAllowed)?;
    match before {
        None => Ok(None),
        Some(before) => rate(counter(before).ok_or(Unknown::NotAllowed)?, later),
    }
}

/// CPU time over the time of every CPU, in percent with two decimals, at most 100.
fn cpu_share(earlier_ms: u64, later_ms: u64, elapsed: Duration, cpus: u32) -> Known<Option<f64>> {
    if cpus == 0 {
        return Err(Unknown::NotSupported);
    }
    let Some(busy_ms) = later_ms.checked_sub(earlier_ms) else {
        return Ok(None);
    };
    let total_us = elapsed.as_micros() * u128::from(cpus);
    if total_us == 0 {
        return Ok(None);
    }
    let hundredths = (u128::from(busy_ms) * 1_000 * 10_000 / total_us).min(10_000);
    Ok(u32::try_from(hundredths).ok().map(|h| f64::from(h) / 100.0))
}

fn heavier_first(sort: Sort, a: &Ranked, b: &Ranked) -> Ordering {
    let memory = || heavier(a.memory.ok(), b.memory.ok(), u64::cmp);
    let by_key = match sort {
        Sort::Cpu => heavier(a.cpu.ok().flatten(), b.cpu.ok().flatten(), f64::total_cmp),
        Sort::Memory => memory(),
        Sort::Io => heavier(a.io.ok().flatten(), b.io.ok().flatten(), u64::cmp),
    };
    by_key.then_with(memory).then(a.pid.cmp(&b.pid))
}

/// The larger value first; a value that is not known after every known one.
fn heavier<T>(a: Option<T>, b: Option<T>, cmp: impl Fn(&T, &T) -> Ordering) -> Ordering {
    match (a, b) {
        (Some(a), Some(b)) => cmp(&b, &a),
        (Some(_), None) => Ordering::Less,
        (None, Some(_)) => Ordering::Greater,
        (None, None) => Ordering::Equal,
    }
}
