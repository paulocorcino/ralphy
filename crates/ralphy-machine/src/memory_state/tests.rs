use super::*;
use crate::Unknown;

const GIB: u64 = 1024 * 1024 * 1024;
/// 16 GB: a whole number of bytes in each hundredth of a percent.
const TOTAL: u64 = 16_000_000_000;

const NORMAL: MemoryState = MemoryState {
    level: Level::Normal,
    short_of: None,
};

fn state(level: Level, short_of: ShortOf) -> MemoryState {
    MemoryState {
        level,
        short_of: Some(short_of),
    }
}

/// Bytes for a share of `TOTAL` given in hundredths of a percent.
fn share(hundredths: u64) -> u64 {
    TOTAL / 10_000 * hundredths
}

/// Windows: available physical memory and commit, both in hundredths of a percent.
fn windows(available: u64, commit: u64, pressure: Known<Pressure>) -> MemoryInputs {
    MemoryInputs {
        system: System::Windows,
        memory: Memory {
            used: TOTAL - share(available),
            total: TOTAL,
            commit: Some((share(commit), TOTAL)),
            swap: None,
        },
        pressure,
    }
}

/// Linux: available memory in hundredths of a percent of memory, and swap
/// as (free, total) in bytes.
fn linux(available: u64, swap: Option<(u64, u64)>) -> MemoryInputs {
    MemoryInputs {
        system: System::Linux,
        memory: Memory {
            used: TOTAL - share(available),
            total: TOTAL,
            commit: None,
            swap: swap.map(|(free, total)| (total - free, total)),
        },
        pressure: Err(Unknown::NotSupported),
    }
}

fn macos(pressure: Pressure) -> MemoryInputs {
    MemoryInputs {
        system: System::Macos,
        memory: Memory {
            used: TOTAL / 2,
            total: TOTAL,
            commit: None,
            swap: Some((GIB, 2 * GIB)),
        },
        pressure: Ok(pressure),
    }
}

/// Each row: the state before, the inputs, the state after.
fn check(rows: &[(Option<MemoryState>, MemoryInputs, Option<MemoryState>)]) {
    for (n, (before, inputs, after)) in rows.iter().enumerate() {
        assert_eq!(
            inputs.state(*before),
            *after,
            "row {n}: {before:?} {inputs:?}"
        );
    }
}

#[test]
fn the_windows_memory_state_follows_its_table() {
    let warn = Ok(Pressure::Warn);
    let normal = Ok(Pressure::Normal);
    check(&[
        (
            None,
            windows(3_000, 5_000, warn),
            Some(state(Level::Low, ShortOf::Physical)),
        ),
        (
            None,
            windows(3_000, 9_000, normal),
            Some(state(Level::Low, ShortOf::Commit)),
        ),
        (
            None,
            windows(3_000, 9_500, normal),
            Some(state(Level::Short, ShortOf::Commit)),
        ),
        (
            None,
            windows(499, 5_000, normal),
            Some(state(Level::Short, ShortOf::Physical)),
        ),
        (None, windows(4_000, 5_000, normal), Some(NORMAL)),
        (None, windows(4_000, 8_999, normal), Some(NORMAL)),
        (None, windows(500, 5_000, normal), Some(NORMAL)),
        (
            None,
            windows(4_000, 5_000, Err(Unknown::Failed)),
            Some(NORMAL),
        ),
    ]);
}

#[test]
fn the_linux_memory_state_follows_its_table() {
    check(&[
        (None, linux(2_000, None), Some(NORMAL)),
        (
            None,
            linux(800, None),
            Some(state(Level::Low, ShortOf::Physical)),
        ),
        (
            None,
            linux(400, None),
            Some(state(Level::Short, ShortOf::Physical)),
        ),
        // 8 GiB of swap, all of it used.
        (
            None,
            linux(400, Some((0, 8 * GIB))),
            Some(state(Level::Short, ShortOf::Swap)),
        ),
        // 6.25 % in all; half of a 1 GiB swap is still free.
        (
            None,
            linux(312, Some((GIB / 2, GIB))),
            Some(state(Level::Low, ShortOf::Physical)),
        ),
        // 8.1 % in all; 5 % of a 2 GiB swap is free.
        (
            None,
            linux(750, Some((share(62), 20 * share(62)))),
            Some(state(Level::Low, ShortOf::Swap)),
        ),
    ]);
}

#[test]
fn the_macos_memory_state_follows_the_pressure_level() {
    check(&[
        (
            None,
            macos(Pressure::Warn),
            Some(state(Level::Low, ShortOf::Physical)),
        ),
        (
            None,
            macos(Pressure::Critical),
            Some(state(Level::Short, ShortOf::Physical)),
        ),
        (None, macos(Pressure::Normal), Some(NORMAL)),
    ]);
}

#[test]
fn a_level_is_left_five_points_below_its_limit() {
    let normal = || Ok(Pressure::Normal);
    let low = Some(state(Level::Low, ShortOf::Commit));
    let short = Some(state(Level::Short, ShortOf::Commit));
    check(&[
        // The low limit of commit, 90 %.
        (Some(NORMAL), windows(4_000, 9_000, normal()), low),
        (low, windows(4_000, 8_600, normal()), low),
        (low, windows(4_000, 8_490, normal()), Some(NORMAL)),
        (Some(NORMAL), windows(4_000, 8_600, normal()), Some(NORMAL)),
        // The short limit of commit, 95 %.
        (low, windows(4_000, 9_500, normal()), short),
        (short, windows(4_000, 9_100, normal()), short),
        (short, windows(4_000, 8_990, normal()), low),
        // The short limit of physical memory, under 5 % available.
        (
            None,
            windows(499, 5_000, normal()),
            Some(state(Level::Short, ShortOf::Physical)),
        ),
        (
            Some(state(Level::Short, ShortOf::Physical)),
            windows(999, 5_000, normal()),
            Some(state(Level::Short, ShortOf::Physical)),
        ),
        (
            Some(state(Level::Short, ShortOf::Physical)),
            windows(1_000, 5_000, normal()),
            Some(NORMAL),
        ),
        // A level held on one resource does not hold another.
        (short, windows(800, 8_000, normal()), Some(NORMAL)),
        // The Linux low limit, under 10 % available.
        (
            None,
            linux(999, None),
            Some(state(Level::Low, ShortOf::Physical)),
        ),
        (
            Some(state(Level::Low, ShortOf::Physical)),
            linux(1_499, None),
            Some(state(Level::Low, ShortOf::Physical)),
        ),
        (
            Some(state(Level::Low, ShortOf::Physical)),
            linux(1_500, None),
            Some(NORMAL),
        ),
    ]);
}

#[test]
fn a_reading_with_no_total_has_no_memory_state() {
    let empty = Memory {
        used: 0,
        total: 0,
        commit: Some((0, 0)),
        swap: None,
    };
    for system in [System::Windows, System::Linux, System::Macos] {
        let inputs = MemoryInputs {
            system,
            memory: empty,
            pressure: Ok(Pressure::Normal),
        };
        assert_eq!(inputs.state(Some(NORMAL)), None, "{system:?}");
    }
}
