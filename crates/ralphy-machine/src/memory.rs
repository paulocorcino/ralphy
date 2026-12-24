//! The memory of the machine, in bytes.

/// Used and total physical memory, and the parts only some systems have:
/// commit (used, limit) on Windows, swap (used, total) on Linux and macOS.
/// `None` is a part this system does not have.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Memory {
    pub used: u64,
    pub total: u64,
    pub commit: Option<(u64, u64)>,
    pub swap: Option<(u64, u64)>,
}
