//! The launcher's side of the handshake on Windows: it waits for the daemon to
//! put it in its console's job, and it lets Ctrl+C pass to the agent.

use std::io;
use std::os::windows::io::{AsRawHandle, FromRawHandle, OwnedHandle};
use std::time::Duration;

use windows_sys::core::BOOL;
use windows_sys::Win32::Foundation::{WAIT_OBJECT_0, WAIT_TIMEOUT};
use windows_sys::Win32::System::Console::{SetConsoleCtrlHandler, CTRL_BREAK_EVENT, CTRL_C_EVENT};
use windows_sys::Win32::System::Threading::{
    OpenEventW, WaitForSingleObject, SYNCHRONIZATION_SYNCHRONIZE,
};

use super::job::wide;

/// Returns once the event `name` is set, or fails after `timeout`. The
/// launcher opens only the event, never the job.
#[expect(unsafe_code, reason = "FFI: OpenEventW and WaitForSingleObject")]
pub fn wait_ready(name: &str, timeout: Duration) -> io::Result<()> {
    let name = wide(name);
    // SAFETY: `name` is a live null-terminated UTF-16 string.
    let raw = unsafe { OpenEventW(SYNCHRONIZATION_SYNCHRONIZE, 0, name.as_ptr()) };
    if raw.is_null() {
        return Err(io::Error::last_os_error());
    }
    // SAFETY: a non-null handle from OpenEventW is owned by nobody else.
    let event = unsafe { OwnedHandle::from_raw_handle(raw) };
    // u32::MAX is INFINITE; a longer wait is cut just below it.
    let ms = u32::try_from(timeout.as_millis()).unwrap_or(u32::MAX - 1);
    // SAFETY: the event is open, with SYNCHRONIZE.
    match unsafe { WaitForSingleObject(event.as_raw_handle(), ms) } {
        WAIT_OBJECT_0 => Ok(()),
        WAIT_TIMEOUT => Err(io::Error::new(
            io::ErrorKind::TimedOut,
            "the console was not ready in time",
        )),
        _ => Err(io::Error::last_os_error()),
    }
}

/// Keeps this process alive on Ctrl+C and Ctrl+Break, and leaves the agent it
/// starts free to see them: a handler routine is not inherited, while the
/// flag of `SetConsoleCtrlHandler(NULL, TRUE)` is.
#[expect(unsafe_code, reason = "FFI: SetConsoleCtrlHandler")]
pub fn ignore_ctrl_c() -> io::Result<()> {
    // SAFETY: `swallow` is a function that lives as long as the process.
    let ok = unsafe { SetConsoleCtrlHandler(Some(swallow), 1) };
    if ok == 0 {
        return Err(io::Error::last_os_error());
    }
    Ok(())
}

extern "system" fn swallow(ctrl: u32) -> BOOL {
    BOOL::from(ctrl == CTRL_C_EVENT || ctrl == CTRL_BREAK_EVENT)
}
