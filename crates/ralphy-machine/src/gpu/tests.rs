// Windows reads its GPUs: `windows_tests.rs`.
#![cfg(not(windows))]

use super::*;

#[test]
fn the_gpu_seam_gives_no_gpu_yet() {
    let gpus = read();
    assert_eq!(gpus.gpus, Vec::new());
    assert_eq!(gpus.none_because, Some(NoGpu::NotReadYet));
}
