//! `/proc/stat` and `/proc/meminfo`.

use crate::{CpuSample, CpuTimes, Known, Memory, Unknown};

/// The CPU times of the `cpu` line and of each `cpuN` line, in clock ticks.
/// Busy is all time but idle and iowait, as `top` counts it.
pub fn proc_stat(text: &str) -> Known<CpuSample> {
    let mut total = None;
    let mut cores = Vec::new();
    for line in text.lines() {
        let mut fields = line.split_ascii_whitespace();
        match fields.next() {
            Some("cpu") => total = Some(cpu_times(fields)?),
            Some(name) if name.starts_with("cpu") => cores.push(cpu_times(fields)?),
            _ => {}
        }
    }
    match total {
        Some(total) if !cores.is_empty() => Ok(CpuSample { total, cores }),
        _ => Err(Unknown::Failed),
    }
}

/// `user nice system idle iowait irq softirq steal`; guest time is already
/// in user time, so it is not added. Kernels before 2.6 stop after idle.
fn cpu_times<'a>(fields: impl Iterator<Item = &'a str>) -> Known<CpuTimes> {
    let ticks = fields
        .take(8)
        .map(|field| field.parse::<u64>().ok())
        .collect::<Option<Vec<u64>>>()
        .filter(|ticks| ticks.len() >= 4)
        .ok_or(Unknown::Failed)?;
    let idle = ticks
        .iter()
        .skip(3)
        .take(2)
        .try_fold(0u64, |sum, t| sum.checked_add(*t));
    let total = ticks.iter().try_fold(0u64, |sum, t| sum.checked_add(*t));
    match (idle, total) {
        (Some(idle), Some(total)) => Ok(CpuTimes {
            busy: total - idle,
            total,
        }),
        _ => Err(Unknown::Failed),
    }
}

/// Used memory is `MemTotal` less `MemAvailable`; swap comes from `SwapTotal`
/// and `SwapFree`. A kernel without `MemAvailable` (before 3.14) gives no
/// memory reading.
pub fn meminfo(text: &str) -> Known<Memory> {
    let total = field(text, "MemTotal")?;
    let available = field(text, "MemAvailable")?;
    let used = total.checked_sub(available).ok_or(Unknown::Failed)?;
    let swap = match (field(text, "SwapTotal"), field(text, "SwapFree")) {
        (Ok(swap_total), Ok(free)) if swap_total > 0 => {
            Some((swap_total.saturating_sub(free), swap_total))
        }
        _ => None,
    };
    Ok(Memory {
        used,
        total,
        commit: None,
        swap,
    })
}

/// `MemTotal` of `/proc/meminfo`, in bytes.
pub fn mem_total(text: &str) -> Known<u64> {
    field(text, "MemTotal")
}

/// The value of the line `<name>: <n> kB`, in bytes.
fn field(text: &str, name: &str) -> Known<u64> {
    let line = text
        .lines()
        .find_map(|line| line.strip_prefix(name)?.strip_prefix(':'))
        .ok_or(Unknown::Failed)?;
    let kib = line
        .trim()
        .strip_suffix("kB")
        .ok_or(Unknown::Failed)?
        .trim()
        .parse::<u64>()
        .ok()
        .ok_or(Unknown::Failed)?;
    kib.checked_mul(1024).ok_or(Unknown::Failed)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_short_or_garbled_cpu_line_is_unknown() {
        assert_eq!(proc_stat("cpu  1 2 3\ncpu0 1 2 3\n"), Err(Unknown::Failed));
        assert_eq!(
            proc_stat("cpu  1 2 x 4\ncpu0 1 2 3 4\n"),
            Err(Unknown::Failed)
        );
        assert_eq!(proc_stat("cpu  1 2 3 4\n"), Err(Unknown::Failed));
    }
}
