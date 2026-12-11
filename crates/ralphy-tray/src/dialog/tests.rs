use super::{available, question, Program, TITLE};
use crate::controller::Consoles;

const CLOSES: &str = "Quit closes them and stops the agents inside.";

#[test]
fn the_quit_question_names_the_open_consoles() {
    assert_eq!(TITLE, "Quit Ralphy?");
    assert_eq!(
        question(Consoles::Open(2)),
        format!("2 consoles are open. {CLOSES}")
    );
    assert_eq!(
        question(Consoles::Open(1)),
        format!("1 console is open. {CLOSES}")
    );
    assert_eq!(
        question(Consoles::Unknown),
        format!("Consoles may be open. {CLOSES}")
    );
    for consoles in [Consoles::Open(1), Consoles::Open(2), Consoles::Unknown] {
        let text = question(consoles);
        assert!(!text.contains("ADR") && !text.contains('#'), "{text}");
    }
}

#[test]
fn linux_asks_with_zenity_or_kdialog() {
    let body = "2 consoles are open.";
    assert_eq!(Program::Zenity.name(), "zenity");
    assert_eq!(
        Program::Zenity.args(body),
        [
            "--question",
            "--title=Quit Ralphy?",
            "--text=2 consoles are open.",
            "--ok-label=Quit",
            "--cancel-label=Cancel",
            "--default-cancel",
        ]
    );
    assert_eq!(Program::Kdialog.name(), "kdialog");
    assert_eq!(
        Program::Kdialog.args(body),
        [
            "--title",
            "Quit Ralphy?",
            "--yes-label",
            "Quit",
            "--no-label",
            "Cancel",
            "--yesno",
            "2 consoles are open."
        ]
    );
}

#[cfg(windows)]
#[test]
fn windows_makes_cancel_the_default_button() {
    use windows_sys::Win32::UI::WindowsAndMessaging::{
        MB_DEFBUTTON2, MB_DEFMASK, MB_OKCANCEL, MB_SETFOREGROUND, MB_TYPEMASK,
    };

    let flags = super::native::ASK_FLAGS;
    assert_eq!(flags & MB_TYPEMASK, MB_OKCANCEL);
    assert_eq!(
        flags & MB_DEFMASK,
        MB_DEFBUTTON2,
        "Cancel is the second button"
    );
    assert_eq!(flags & MB_SETFOREGROUND, MB_SETFOREGROUND);
}

#[test]
fn with_neither_program_there_is_no_dialog() {
    let folder = tempfile::tempdir().expect("a temp folder");
    let path_var = folder.path().as_os_str();
    assert_eq!(available(path_var), None);
    std::fs::write(folder.path().join("zenity"), "").expect("a zenity file");
    assert_eq!(available(path_var), Some(Program::Zenity));
}
