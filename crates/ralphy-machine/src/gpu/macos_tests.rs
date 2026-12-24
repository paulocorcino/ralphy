//! The macOS GPU rules on the `PerformanceStatistics` of the operator's Intel
//! Mac, recorded on macOS 12.7.6 in `tests/fixtures/gpu/macos/`, and on
//! hand-made dictionaries.

use std::collections::HashMap;

use super::*;

/// The recorded `IntelAccelerator` statistics. Several values are above
/// `i64::MAX`; `serde_json` reads each one exactly as a `u64`.
fn intel_accelerator() -> HashMap<String, u64> {
    let path = concat!(
        env!("CARGO_MANIFEST_DIR"),
        "/tests/fixtures/gpu/macos/intel-accelerator.json"
    );
    let text = std::fs::read_to_string(path).expect("the recorded statistics");
    serde_json::from_str(&text).expect("each statistic is a u64")
}

fn lookup(statistics: &HashMap<String, u64>) -> impl Fn(&str) -> Option<u64> + '_ {
    |key| statistics.get(key).copied()
}

#[test]
fn the_recorded_intel_accelerator_gives_busy_and_memory() {
    let statistics = intel_accelerator();

    let gpu = gpu(0, Some("IntelAccelerator".to_owned()), lookup(&statistics));

    assert_eq!(
        gpu,
        Gpu {
            name: "IntelAccelerator".to_owned(),
            busy: Ok(0.0),
            memory_used: Ok(134_963_200),
            memory_total: Err(Unknown::NotSupported),
        }
    );
}

#[test]
fn gpu_activity_is_the_fallback_busy_key() {
    let statistics = HashMap::from([("GPU Activity(%)".to_owned(), 12)]);

    let gpu = gpu(0, None, lookup(&statistics));

    assert_eq!(gpu.busy, Ok(12.0));
}

#[test]
fn a_missing_memory_key_is_unknown() {
    let statistics = HashMap::from([("Device Utilization %".to_owned(), 30)]);

    let gpu = gpu(1, None, lookup(&statistics));

    assert_eq!(gpu.memory_used, Err(Unknown::NotSupported));
    assert_eq!(gpu.busy, Ok(30.0));
}
