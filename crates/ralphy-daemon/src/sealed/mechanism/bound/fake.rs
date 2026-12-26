//! A computer that a store key can be tied to, on every system that runs the tests.

use std::cell::Cell;

use super::Machine;

thread_local! {
    static INSTALLED: Cell<bool> = const { Cell::new(false) };
}

/// Makes this thread run on that computer; the guard puts the real one back.
pub(in crate::sealed::mechanism) fn install() -> Installed {
    INSTALLED.set(true);
    Installed
}

pub(in crate::sealed::mechanism) struct Installed;

impl Drop for Installed {
    fn drop(&mut self) {
        INSTALLED.set(false);
    }
}

pub(super) fn current() -> Option<Machine> {
    INSTALLED
        .get()
        .then(|| Machine::of(&[b"the computer of a test"]))
}
