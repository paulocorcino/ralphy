//! The GPUs of macOS: not read yet, so a reading holds none.

use super::{Gpus, NoGpu};

pub(super) fn read() -> Gpus {
    Gpus::none(NoGpu::NotReadYet)
}
