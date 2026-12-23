//! The listening sockets of macOS are not read yet.

use super::{Listeners, Why};

/// No row, and the reason.
pub(super) fn read() -> Listeners {
    Listeners {
        rows: Vec::new(),
        cut: Some(Why::NotReadYet),
    }
}
