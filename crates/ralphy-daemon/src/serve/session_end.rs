//! A hidden window that hears when Windows ends the session: a daemon with no
//! console gets no other request to stop (ADR-0083 amendment 2026-12-28 (3)).

#![expect(
    unsafe_code,
    reason = "FFI: a window class, its window and its messages"
)]

use std::cell::RefCell;
use std::io;
use std::ptr::{null, null_mut};

use anyhow::{Context, Result};
use ralphy_proc_util::shutdown_level::{self, ShutdownLevel};
use windows_sys::Win32::Foundation::{HWND, LPARAM, LRESULT, WPARAM};
use windows_sys::Win32::System::LibraryLoader::GetModuleHandleW;
use windows_sys::Win32::UI::WindowsAndMessaging::{
    CreateWindowExW, DefWindowProcW, DispatchMessageW, GetMessageW, RegisterClassW, MSG,
    WM_ENDSESSION, WNDCLASSW,
};

type OnEnd = Box<dyn FnOnce()>;

thread_local! {
    /// What the window of this thread runs once, when the session ends.
    static ON_END: RefCell<Option<OnEnd>> = const { RefCell::new(None) };
}

/// Run `on_end` when Windows ends the session, before it ends the agents.
/// Windows waits for it, for about 5 seconds.
pub(super) fn listen(on_end: impl FnOnce() + Send + 'static) {
    let window = std::thread::Builder::new().name("session-end".to_owned());
    let started = window.spawn(move || match open(Box::new(on_end)) {
        Ok(_window) => pump(),
        Err(e) => tracing::warn!("the daemon does not hear a shutdown of Windows: {e:#}"),
    });
    if let Err(e) = started {
        tracing::warn!("the daemon does not hear a shutdown of Windows: {e}");
    }
}

/// Make the window on this thread. It is a top-level window that is never
/// shown: a message-only window does not get the messages of a shutdown.
fn open(on_end: OnEnd) -> Result<HWND> {
    shutdown_level::set(ShutdownLevel::First).context("setting the shutdown level")?;
    ON_END.set(Some(on_end));
    let class: Vec<u16> = "RalphySessionEnd\0".encode_utf16().collect();
    // SAFETY: `class` ends with a zero and outlives both calls, `answer` has the
    // signature of a window procedure, and null is allowed where it is given.
    let window = unsafe {
        let instance = GetModuleHandleW(null());
        let of_class = WNDCLASSW {
            lpfnWndProc: Some(answer),
            hInstance: instance,
            lpszClassName: class.as_ptr(),
            ..std::mem::zeroed()
        };
        RegisterClassW(&raw const of_class);
        CreateWindowExW(
            0,
            class.as_ptr(),
            class.as_ptr(),
            0,
            0,
            0,
            0,
            0,
            null_mut(),
            null_mut(),
            instance,
            null(),
        )
    };
    if window.is_null() {
        return Err(io::Error::last_os_error()).context("making the hidden window");
    }
    Ok(window)
}

/// Give the messages of this thread to its window for the life of the process.
fn pump() {
    // SAFETY: `message` is a live, writable MSG for each call.
    unsafe {
        let mut message: MSG = std::mem::zeroed();
        while GetMessageW(&raw mut message, null_mut(), 0, 0) > 0 {
            DispatchMessageW(&raw const message);
        }
    }
}

/// The window procedure. `DefWindowProcW` answers yes to the question whether
/// the session may end. Windows goes on when `WM_ENDSESSION` returns.
unsafe extern "system" fn answer(window: HWND, kind: u32, ends: WPARAM, what: LPARAM) -> LRESULT {
    if kind == WM_ENDSESSION {
        if ends != 0 {
            if let Some(on_end) = ON_END.take() {
                on_end();
            }
        }
        return 0;
    }
    // SAFETY: the arguments are the ones Windows gave this procedure.
    unsafe { DefWindowProcW(window, kind, ends, what) }
}

#[cfg(test)]
mod tests {
    use std::cell::Cell;
    use std::rc::Rc;

    use windows_sys::Win32::UI::WindowsAndMessaging::{SendMessageW, WM_QUERYENDSESSION};

    use super::*;

    fn send(window: HWND, kind: u32, ends: WPARAM) -> LRESULT {
        // SAFETY: `window` is a window of this thread, and both messages carry numbers.
        unsafe { SendMessageW(window, kind, ends, 0) }
    }

    #[test]
    fn only_the_end_of_the_session_runs_the_save_and_waits_for_it() {
        let saved = Rc::new(Cell::new(0));
        let count = Rc::clone(&saved);
        let window = open(Box::new(move || count.set(count.get() + 1))).expect("the window");
        assert_eq!(
            send(window, WM_QUERYENDSESSION, 0),
            1,
            "it blocks no shutdown"
        );
        send(window, WM_ENDSESSION, 0);
        assert_eq!(saved.get(), 0, "another program blocked the shutdown");
        send(window, WM_ENDSESSION, 1);
        assert_eq!(saved.get(), 1, "the save ended before the answer");
    }
}
