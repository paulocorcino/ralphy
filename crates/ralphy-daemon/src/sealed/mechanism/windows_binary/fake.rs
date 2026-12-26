//! The WSL that a test of this thread runs in: its drives are in a folder of the test.

use std::cell::RefCell;

use super::Host;

thread_local! {
    static CURRENT: RefCell<Option<Host>> = const { RefCell::new(None) };
}

/// Makes this thread run in `host`; the guard puts the real one back.
pub(super) fn install(host: Host) -> Installed {
    CURRENT.with(|current| current.replace(Some(host)));
    Installed
}

pub(super) struct Installed;

impl Drop for Installed {
    fn drop(&mut self) {
        CURRENT.with(|current| current.replace(None));
    }
}

pub(super) fn current() -> Option<Host> {
    CURRENT.with(|current| current.borrow().clone())
}
