//! The question Quit asks before open consoles close, in the dialog of the
//! system (ADR-0097 D6). The words follow ADR-0065 §10.

use std::ffi::OsStr;
use std::process::Command;

use crate::controller::Consoles;

/// The title of the question.
pub(crate) const TITLE: &str = "Quit Ralphy?";

/// What shows the question.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Dialog {
    /// `MessageBoxW` on Windows, `NSAlert` on macOS.
    Native,
    /// A program on `PATH`, on Linux.
    Program(Program),
}

/// A Linux program that asks a yes or no question; exit code 0 is yes.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Program {
    Zenity,
    Kdialog,
}

impl Program {
    pub(crate) fn name(self) -> &'static str {
        match self {
            Program::Zenity => "zenity",
            Program::Kdialog => "kdialog",
        }
    }

    /// The arguments that ask `body` under the title.
    pub(crate) fn args(self, body: &str) -> Vec<String> {
        match self {
            Program::Zenity => vec![
                "--question".to_owned(),
                format!("--title={TITLE}"),
                format!("--text={body}"),
                "--ok-label=Quit".to_owned(),
                "--cancel-label=Cancel".to_owned(),
                "--default-cancel".to_owned(),
            ],
            Program::Kdialog => vec![
                "--title".to_owned(),
                TITLE.to_owned(),
                "--yes-label".to_owned(),
                "Quit".to_owned(),
                "--no-label".to_owned(),
                "Cancel".to_owned(),
                "--yesno".to_owned(),
                body.to_owned(),
            ],
        }
    }
}

/// The text of the question for `consoles`.
pub(crate) fn question(consoles: Consoles) -> String {
    let open = match consoles {
        Consoles::None => return "Quit stops Ralphy.".to_owned(),
        Consoles::Open(1) => "1 console is open.".to_owned(),
        Consoles::Open(count) => format!("{count} consoles are open."),
        Consoles::Unknown => "Consoles may be open.".to_owned(),
    };
    format!("{open} Quit closes them and stops the agents inside.")
}

/// The dialog of this system: the native one on Windows and macOS; on Linux
/// zenity or kdialog, when `PATH` has one.
pub(crate) fn find() -> Option<Dialog> {
    if cfg!(target_os = "linux") {
        let path_var = std::env::var_os("PATH").unwrap_or_default();
        available(&path_var).map(Dialog::Program)
    } else {
        Some(Dialog::Native)
    }
}

/// zenity, else kdialog, when a folder of the `PATH` value `path_var` has it.
pub(crate) fn available(path_var: &OsStr) -> Option<Program> {
    [Program::Zenity, Program::Kdialog]
        .into_iter()
        .find(|program| {
            std::env::split_paths(path_var).any(|folder| folder.join(program.name()).is_file())
        })
}

/// Ask whether Quit may close `consoles`; true is yes. A dialog that fails is no.
pub(crate) fn ask(dialog: Dialog, consoles: Consoles) -> bool {
    let body = question(consoles);
    match dialog {
        Dialog::Native => native::ask(&body),
        Dialog::Program(program) => ask_with(program, &body),
    }
}

fn ask_with(program: Program, body: &str) -> bool {
    match Command::new(program.name())
        .args(program.args(body))
        .status()
    {
        Ok(status) => status.success(),
        Err(e) => {
            tracing::warn!("asking with {}: {e}", program.name());
            false
        }
    }
}

#[cfg(windows)]
mod native {
    use windows_sys::Win32::UI::WindowsAndMessaging::{
        MessageBoxW, IDOK, MB_DEFBUTTON2, MB_ICONWARNING, MB_OKCANCEL, MB_SETFOREGROUND,
        MESSAGEBOX_STYLE,
    };

    use super::TITLE;

    /// OK and Cancel, Cancel the default so a stray Enter stops nothing; in front.
    pub(super) const ASK_FLAGS: MESSAGEBOX_STYLE =
        MB_OKCANCEL | MB_ICONWARNING | MB_DEFBUTTON2 | MB_SETFOREGROUND;

    #[expect(unsafe_code, reason = "FFI: MessageBoxW")]
    pub(super) fn ask(body: &str) -> bool {
        let title = wide(TITLE);
        let body = wide(body);
        // SAFETY: both strings end in a NUL and outlive the call; there is no owner window.
        let answer = unsafe {
            MessageBoxW(
                std::ptr::null_mut(),
                body.as_ptr(),
                title.as_ptr(),
                ASK_FLAGS,
            )
        };
        answer == IDOK
    }

    fn wide(text: &str) -> Vec<u16> {
        text.encode_utf16().chain(std::iter::once(0)).collect()
    }
}

#[cfg(target_os = "macos")]
mod native {
    use objc2::MainThreadMarker;
    use objc2_app_kit::{NSAlert, NSAlertFirstButtonReturn};
    use objc2_foundation::NSString;

    use super::TITLE;

    pub(super) fn ask(body: &str) -> bool {
        let Some(main_thread) = MainThreadMarker::new() else {
            tracing::warn!("the quit question can only be asked on the main thread");
            return false;
        };
        let alert = NSAlert::new(main_thread);
        alert.setMessageText(&NSString::from_str(TITLE));
        alert.setInformativeText(&NSString::from_str(body));
        alert.addButtonWithTitle(&NSString::from_str("Quit"));
        alert.addButtonWithTitle(&NSString::from_str("Cancel"));
        alert.runModal() == NSAlertFirstButtonReturn
    }
}

#[cfg(not(any(windows, target_os = "macos")))]
mod native {
    /// Linux has no native dialog: `find` gives a program instead.
    pub(super) fn ask(_body: &str) -> bool {
        tracing::warn!("this system has no native dialog: Quit does not go on");
        false
    }
}

#[cfg(test)]
mod tests;
