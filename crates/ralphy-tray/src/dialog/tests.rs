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
            "--text=2 consoles are open."
        ]
    );
    assert_eq!(Program::Kdialog.name(), "kdialog");
    assert_eq!(
        Program::Kdialog.args(body),
        ["--title", "Quit Ralphy?", "--yesno", "2 consoles are open."]
    );
}

#[test]
fn with_neither_program_there_is_no_dialog() {
    let folder = tempfile::tempdir().expect("a temp folder");
    let path_var = folder.path().as_os_str();
    assert_eq!(available(path_var), None);
    std::fs::write(folder.path().join("zenity"), "").expect("a zenity file");
    assert_eq!(available(path_var), Some(Program::Zenity));
}
