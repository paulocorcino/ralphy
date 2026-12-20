//! The eviction token of one attachment and the reason it fired.

use std::sync::{Mutex, PoisonError};

use tokio::sync::Notify;

use super::EndReason;

/// The eviction signal one bridge waits on, carrying WHY it fired. The token is
/// the only object spanning the firing side (a takeover, a close, the pump's
/// EOF) and the waiting side (the bridge loop), so the reason has to live here
/// for the bridge to be able to announce it.
#[derive(Debug)]
pub struct EvictToken {
    pub notify: Notify,
    reason: Mutex<Option<EndReason>>,
}

impl EvictToken {
    pub(super) fn new() -> Self {
        Self {
            notify: Notify::new(),
            reason: Mutex::new(None),
        }
    }

    /// Record the reason, THEN wake. The order is load-bearing: `notify_one`
    /// stores a permit when the waiter is momentarily not parked, so the wake can
    /// be observed at any later poll — and every such poll must already see the
    /// reason, or the bridge would announce a deliberate end it cannot name.
    pub(super) fn fire(&self, reason: EndReason) {
        *self.reason.lock().unwrap_or_else(PoisonError::into_inner) = Some(reason);
        self.notify.notify_one();
    }

    /// Why this attachment was evicted, or `None` if it was not.
    pub fn reason(&self) -> Option<EndReason> {
        *self.reason.lock().unwrap_or_else(PoisonError::into_inner)
    }
}
