//! What a child process inherits from this one on Windows.

/// Keep every handle this process holds now out of the children it starts from
/// now on; a no-op off Windows. A detached daemon held the output of its caller:
/// the standard handle (measured 2026-10-02: `ralphy daemon restart | tail`
/// waited for the daemon), or one more copy of it that the caller also passed on
/// (measured 2026-12-30: the same command through SSH did not return in 90 s).
/// A handle a `Command` passes is a duplicate made later, so it still works.
///
/// Call it while no other thread starts a process: that child could lose its output.
pub fn keep_handles_from_children() {
    #[cfg(windows)]
    windows::keep_all();
}

#[cfg(windows)]
mod windows {
    use windows_sys::Win32::Foundation::{
        GetHandleInformation, SetHandleInformation, HANDLE, HANDLE_FLAG_INHERIT,
    };
    use windows_sys::Win32::System::Threading::{GetCurrentProcess, GetProcessHandleCount};

    /// Handle values are multiples of 4, and the system uses the low ones again first.
    const STEP: usize = 4;
    /// Where the search ends when the count is wrong, because a handle closed meanwhile.
    const LAST: usize = 1 << 18;

    pub(super) fn keep_all() {
        let mut left = open_handles();
        for value in (STEP..=LAST).step_by(STEP) {
            if left == 0 {
                return;
            }
            let handle: HANDLE = std::ptr::with_exposed_provenance_mut(value);
            if let Some(flags) = flags_of(handle) {
                left -= 1;
                if flags & HANDLE_FLAG_INHERIT != 0 {
                    keep(handle);
                }
            }
        }
    }

    #[expect(unsafe_code, reason = "FFI: GetProcessHandleCount")]
    fn open_handles() -> u32 {
        let mut count = 0;
        // SAFETY: the current-process pseudo handle is always valid, and `count` is a
        // valid out-parameter.
        let asked = unsafe { GetProcessHandleCount(GetCurrentProcess(), &raw mut count) };
        if asked == 0 {
            // The search then goes to its end.
            return u32::MAX;
        }
        count
    }

    /// The flags of `handle`, or `None` when this process has no such handle.
    #[expect(unsafe_code, reason = "FFI: GetHandleInformation")]
    fn flags_of(handle: HANDLE) -> Option<u32> {
        let mut flags = 0;
        // SAFETY: the call reads no memory of the handle, it fails for a value that is
        // not open, and `flags` is a valid out-parameter.
        (unsafe { GetHandleInformation(handle, &raw mut flags) } != 0).then_some(flags)
    }

    #[expect(unsafe_code, reason = "FFI: SetHandleInformation")]
    fn keep(handle: HANDLE) {
        // SAFETY: it changes only the inherit flag, and fails for a handle that closed.
        if unsafe { SetHandleInformation(handle, HANDLE_FLAG_INHERIT, 0) } == 0 {
            tracing::debug!(
                error = %std::io::Error::last_os_error(),
                "could not keep a handle from child processes"
            );
        }
    }
}
