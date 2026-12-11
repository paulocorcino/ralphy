//! One wait for events. Windows serves the messages of the thread that built
//! the icon; macOS serves the events of `AppKit` on the main thread; the ksni backend
//! on Linux runs its own D-Bus thread, so Linux only sleeps.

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

/// Set up the application once, then serve the events of `AppKit` until `wait` ends.
/// The first call comes before the icon is built.
#[cfg(target_os = "macos")]
#[expect(
    unsafe_code,
    reason = "FFI: NSDefaultRunLoopMode, an immutable extern constant of Foundation"
)]
pub(super) fn pump(wait: Duration) {
    use objc2::MainThreadMarker;
    use objc2_app_kit::{NSApplication, NSApplicationActivationPolicy, NSEventMask};
    use objc2_foundation::{NSDate, NSDefaultRunLoopMode};

    static STARTED: std::sync::Once = std::sync::Once::new();

    objc2::rc::autoreleasepool(|_| {
        let mtm = MainThreadMarker::new()
            .expect("`ralphy tray` runs the tray from `main`, on the main thread");
        let app = NSApplication::sharedApplication(mtm);
        STARTED.call_once(|| {
            // No Dock icon: the same as `LSUIElement` in an app bundle (ADR-0097 D10).
            app.setActivationPolicy(NSApplicationActivationPolicy::Accessory);
            app.finishLaunching();
        });
        let until = NSDate::dateWithTimeIntervalSinceNow(wait.as_secs_f64());
        // SAFETY: an immutable extern constant of Foundation; the dynamic loader
        // sets it before `main` runs.
        let mode = unsafe { NSDefaultRunLoopMode };
        while let Some(event) = app.nextEventMatchingMask_untilDate_inMode_dequeue(
            NSEventMask::Any,
            Some(&until),
            mode,
            true,
        ) {
            app.sendEvent(&event);
        }
    });
}

/// Wait `wait`.
#[cfg(not(any(windows, target_os = "macos")))]
pub(super) fn pump(wait: Duration) {
    std::thread::sleep(wait);
}
