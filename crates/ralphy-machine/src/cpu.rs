//! CPU times and the busy share between two readings: time spent, as each
//! system's own tool shows it, at most 100 % (ADR-0107 D6).

/// The busy and the total time of one CPU, or of all of them, in the unit of
/// the system (ticks, or 100 ns on Windows). Both only grow while it runs.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct CpuTimes {
    pub busy: u64,
    pub total: u64,
}

/// One reading of the cumulative CPU times: the whole machine and each logical CPU.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct CpuSample {
    pub total: CpuTimes,
    pub cores: Vec<CpuTimes>,
}

/// The share of time the CPUs were busy between two readings, in percent.
/// `None` is a share that cannot be known: the first reading, or a counter
/// that went back.
#[derive(Debug, Clone, PartialEq)]
pub struct Cpu {
    pub busy: Option<f64>,
    pub cores: Vec<Option<f64>>,
}

impl Cpu {
    /// The first reading: no time has passed yet, so no share is known.
    pub fn first(now: &CpuSample) -> Self {
        Self {
            busy: None,
            cores: vec![None; now.cores.len()],
        }
    }

    /// The busy share between `earlier` and `later`. When the number of CPUs
    /// changed, no core share is known.
    pub fn between(earlier: &CpuSample, later: &CpuSample) -> Self {
        let cores = if earlier.cores.len() == later.cores.len() {
            earlier
                .cores
                .iter()
                .zip(&later.cores)
                .map(|(a, b)| busy_share(*a, *b))
                .collect()
        } else {
            vec![None; later.cores.len()]
        };
        Self {
            busy: busy_share(earlier.total, later.total),
            cores,
        }
    }
}

/// Busy time over total time, in percent with two decimals, at most 100.
fn busy_share(earlier: CpuTimes, later: CpuTimes) -> Option<f64> {
    let total = later.total.checked_sub(earlier.total).filter(|t| *t > 0)?;
    let busy = later.busy.checked_sub(earlier.busy)?.min(total);
    let hundredths = u128::from(busy) * 10_000 / u128::from(total);
    Some(f64::from(u32::try_from(hundredths).ok()?) / 100.0)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn times(busy: u64, total: u64) -> CpuTimes {
        CpuTimes { busy, total }
    }

    #[test]
    fn a_share_is_at_most_100_and_unknown_when_a_counter_goes_back() {
        assert_eq!(busy_share(times(0, 0), times(900, 600)), Some(100.0));
        assert_eq!(busy_share(times(10, 100), times(5, 200)), None);
        assert_eq!(busy_share(times(10, 100), times(10, 100)), None);
    }
}
