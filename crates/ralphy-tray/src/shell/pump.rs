//! One wait for events. Windows serves the messages of the thread that built
//! the icon; the other systems sleep until their shells come.

use std::time::Duration;

/// Serve the waiting window messages, then wait at most `wait` for new input.
#[cfg(windows)]
#[expect(
    unsafe_code,
    reason = "FFI: PeekMessageW, DispatchMessageW and MsgWaitForMultipleObjects"
)]
pub(super) fn pump(wait: Duration) {
    use windows_sys::Win32::UI::WindowsAndMessaging::{
        DispatchMessageW, MsgWaitForMultipleObjects, PeekMessageW, TranslateMessage, MSG,
        PM_REMOVE, QS_ALLINPUT,
    };

    let mut msg = MSG::default();
    // SAFETY: `msg` outlives the call; a null window reads every message of this thread.
    while unsafe { PeekMessageW(&raw mut msg, std::ptr::null_mut(), 0, 0, PM_REMOVE) } != 0 {
        // SAFETY: PeekMessageW filled `msg` just above.
        unsafe {
            TranslateMessage(&raw const msg);
            DispatchMessageW(&raw const msg);
        }
    }
    let millis = u32::try_from(wait.as_millis()).unwrap_or(u32::MAX);
    // SAFETY: no handle to wait on; the call returns on new input or after `millis`.
    unsafe { MsgWaitForMultipleObjects(0, std::ptr::null(), 0, millis, QS_ALLINPUT) };
}

/// Wait `wait`.
#[cfg(not(windows))]
pub(super) fn pump(wait: Duration) {
    std::thread::sleep(wait);
}
