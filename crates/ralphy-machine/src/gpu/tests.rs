// Windows and Linux read their GPUs: `windows_tests.rs`, `linux_tests.rs`.
#![cfg(not(any(windows, target_os = "linux")))]

use super::*;

#[test]
fn the_gpu_seam_gives_no_gpu_yet() {
    let gpus = read();
    assert_eq!(gpus.gpus, Vec::new());
    assert_eq!(gpus.none_because, Some(NoGpu::NotReadYet));
}
