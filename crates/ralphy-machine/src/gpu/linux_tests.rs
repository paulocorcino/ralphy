//! The Linux GPU rules on NVML samples, and on the hand-made sysfs trees in
//! `tests/fixtures/gpu/linux/` (vendor ids and values made up).

use std::path::PathBuf;

use super::*;
use crate::Unknown;

fn tree(name: &str) -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR")).join(format!("tests/fixtures/gpu/linux/{name}"))
}

const MIB: u64 = 1 << 20;

#[test]
fn nvml_loads_from_absolute_system_paths_only() {
    for path in NVML_PATHS {
        assert!(path.starts_with('/'), "{path} is not absolute");
        assert!(!path.contains(".."), "{path} leaves its folder");
    }
    assert!(
        NVML_PATHS.contains(&"/usr/lib/wsl/lib/libnvidia-ml.so.1"),
        "{NVML_PATHS:?}"
    );
}

#[test]
fn an_nvml_sample_gives_busy_and_memory() {
    let sample = NvmlSample {
        name: Ok("A graphics card".to_owned()),
        busy: Ok(22),
        memory_used: Ok(2441 * MIB),
        memory_total: Ok(12288 * MIB),
    };

    let gpu = nvml_gpu(0, sample);

    assert_eq!(
        gpu,
        Gpu {
            name: "A graphics card".to_owned(),
            busy: Ok(22.0),
            memory_used: Ok(2441 * MIB),
            memory_total: Ok(12288 * MIB),
        }
    );
}

#[test]
fn amd_sysfs_gives_busy_and_vram() {
    let gpus = gpus(&[], &tree("amd"));

    let read: Vec<(Known<f64>, Known<u64>, Known<u64>)> = gpus
        .iter()
        .map(|gpu| (gpu.busy, gpu.memory_used, gpu.memory_total))
        .collect();
    assert_eq!(
        read,
        vec![(Ok(37.0), Ok(1024 * MIB), Ok(8192 * MIB))],
        "{gpus:?}"
    );
}

#[test]
fn an_intel_card_alone_gives_no_gpu() {
    let gpus = gpus(&[], &tree("intel"));

    assert_eq!(gpus, Vec::new());
}

#[test]
fn an_unreadable_busy_value_is_unknown() {
    let gpus = gpus(&[], &tree("unreadable-busy"));

    let busy: Vec<Known<f64>> = gpus.iter().map(|gpu| gpu.busy).collect();
    assert_eq!(busy, vec![Err(Unknown::Failed)], "{gpus:?}");
}
