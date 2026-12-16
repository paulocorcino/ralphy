//! The operator's interactive shell, shared by the free console and `vault shell`.

use std::ffi::OsString;
use std::process::{Command, ExitStatus};

/// The platform's default interactive shell (issue #167).
/// Windows prefers `pwsh` (PowerShell 7), falling back to Windows PowerShell,
/// then `%ComSpec%`/`cmd.exe` (both always present, unlike `pwsh`) so a shell
/// still starts on a box without PowerShell 7. Off Windows, the user's
/// login shell (`$SHELL`), falling back to `/bin/sh`.
pub fn default_shell() -> OsString {
    if cfg!(windows) {
        crate::locate_program("pwsh")
            .or_else(|| crate::locate_program("powershell"))
            .map(Into::into)
            .or_else(|| std::env::var_os("ComSpec"))
            .unwrap_or_else(|| "cmd.exe".into())
    } else {
        std::env::var_os("SHELL").unwrap_or_else(|| "/bin/sh".into())
    }
}

/// Runs `cmd` as the program of this terminal until it ends. A Ctrl+C reaches every process
/// of the terminal, and this one must not end under the shell it started: on Unix this
/// process becomes `cmd` (exec, which returns only its error); on Windows it ignores
/// Ctrl+C and Ctrl+Break while it waits.
pub fn run_in_this_terminal(cmd: &mut Command) -> std::io::Result<ExitStatus> {
    #[cfg(unix)]
    {
        use std::os::unix::process::CommandExt;
        Err(cmd.exec())
    }
    #[cfg(windows)]
    {
        interrupts::ignore()?;
        cmd.status()
    }
    #[cfg(not(any(unix, windows)))]
    cmd.status()
}

#[cfg(windows)]
#[expect(
    unsafe_code,
    reason = "FFI: SetConsoleCtrlHandler for Ctrl+C and Ctrl+Break"
)]
mod interrupts {
    use windows_sys::core::BOOL;
    use windows_sys::Win32::System::Console::{
        SetConsoleCtrlHandler, CTRL_BREAK_EVENT, CTRL_C_EVENT,
    };

    /// `TRUE` keeps Ctrl+C and Ctrl+Break from the default handler, which ends the process. A
    /// handler, unlike a null one, is not inherited, so the child still gets both.
    extern "system" fn on_event(event: u32) -> BOOL {
        BOOL::from(matches!(event, CTRL_C_EVENT | CTRL_BREAK_EVENT))
    }

    pub(super) fn ignore() -> std::io::Result<()> {
        // SAFETY: the handler is a function that lives for the whole process.
        if unsafe { SetConsoleCtrlHandler(Some(on_event), 1) } == 0 {
            return Err(std::io::Error::last_os_error());
        }
        Ok(())
    }
}
