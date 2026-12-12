//! Find a visible ADE window of one browser process and bring it to the front.

use windows_sys::core::BOOL;
use windows_sys::Win32::Foundation::{HWND, LPARAM};
use windows_sys::Win32::UI::WindowsAndMessaging::{
    EnumWindows, GetWindowTextW, GetWindowThreadProcessId, IsIconic, IsWindowVisible,
    SetForegroundWindow, ShowWindow, SW_RESTORE,
};

use super::is_ade_title;

struct Search {
    pid: u32,
    found: Option<HWND>,
}

/// Bring a visible ADE window of process `pid` to the front; false when it has none.
pub(super) fn focus_ade_window(pid: u32) -> bool {
    find(pid).is_some_and(bring_to_front)
}

#[expect(unsafe_code, reason = "FFI: EnumWindows")]
fn find(pid: u32) -> Option<HWND> {
    let mut search = Search { pid, found: None };
    let lparam = std::ptr::from_mut(&mut search)
        .expose_provenance()
        .cast_signed();
    // SAFETY: `each` reads `search` only during this call, and `search` outlives it.
    unsafe { EnumWindows(Some(each), lparam) };
    search.found
}

#[expect(unsafe_code, reason = "FFI: EnumWindows callback")]
unsafe extern "system" fn each(hwnd: HWND, lparam: LPARAM) -> BOOL {
    let search = std::ptr::with_exposed_provenance_mut::<Search>(lparam.cast_unsigned());
    // SAFETY: `find` passes a pointer to its live `Search`, used by no one else meanwhile.
    let search = unsafe { &mut *search };
    if search.found.is_none() && is_visible_of(hwnd, search.pid) && is_ade_title(&title_of(hwnd)) {
        search.found = Some(hwnd);
    }
    1
}

#[expect(
    unsafe_code,
    reason = "FFI: GetWindowThreadProcessId and IsWindowVisible"
)]
fn is_visible_of(hwnd: HWND, pid: u32) -> bool {
    let mut owner = 0u32;
    // SAFETY: `hwnd` comes from EnumWindows and `owner` outlives the call.
    unsafe { GetWindowThreadProcessId(hwnd, &raw mut owner) };
    // SAFETY: `hwnd` comes from EnumWindows; a closed window answers false.
    owner == pid && unsafe { IsWindowVisible(hwnd) } != 0
}

#[expect(unsafe_code, reason = "FFI: GetWindowTextW")]
fn title_of(hwnd: HWND) -> String {
    let mut buf = [0u16; 256];
    let capacity = i32::try_from(buf.len()).unwrap_or(i32::MAX);
    // SAFETY: the buffer outlives the call and holds `capacity` characters.
    let written = unsafe { GetWindowTextW(hwnd, buf.as_mut_ptr(), capacity) };
    let len = usize::try_from(written).unwrap_or(0);
    String::from_utf16_lossy(buf.get(..len).unwrap_or_default())
}

#[expect(
    unsafe_code,
    reason = "FFI: IsIconic, ShowWindow and SetForegroundWindow"
)]
fn bring_to_front(hwnd: HWND) -> bool {
    // SAFETY: `hwnd` comes from EnumWindows; a window closed since then only fails the calls.
    unsafe {
        if IsIconic(hwnd) != 0 {
            ShowWindow(hwnd, SW_RESTORE);
        }
        SetForegroundWindow(hwnd) != 0
    }
}
