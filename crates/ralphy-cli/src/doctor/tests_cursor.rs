use super::*;
use ralphy_agent_cursor::CursorLogin;

fn report_with(login: Option<CursorLogin>) -> DoctorReport {
    let facts = MachineFacts {
        agents: vec![(Agent::Cursor, "2026.01.01".to_owned())],
        cursor_login: login,
        ..MachineFacts::default()
    };
    evaluate(&facts, false)
}

fn cursor_login(report: &DoctorReport) -> Option<&ToolLine> {
    report.tools.iter().find(|t| t.name == "cursor login")
}

#[test]
fn doctor_warns_on_a_cursor_login_not_accepted() {
    let report = report_with(Some(CursorLogin::NotAccepted));
    let line = cursor_login(&report).expect("a cursor login line");
    assert!(!line.ok);
    assert!(!line.required);
    assert_eq!(line.fix.as_deref(), Some("agent login"));
    assert!(line.text.contains("no longer accepted"), "{}", line.text);
}

#[test]
fn doctor_warns_on_a_logged_out_cursor() {
    let report = report_with(Some(CursorLogin::LoggedOut));
    let line = cursor_login(&report).expect("a cursor login line");
    assert!(!line.ok);
    assert_eq!(line.fix.as_deref(), Some("agent login"));
}

#[test]
fn doctor_shows_a_cursor_login_ok() {
    let report = report_with(Some(CursorLogin::LoggedIn));
    let line = cursor_login(&report).expect("a cursor login line");
    assert!(line.ok);
    assert!(!line.required);
    assert_eq!(line.fix, None);
}

#[test]
fn no_cursor_login_line_without_cursor() {
    assert!(cursor_login(&report_with(None)).is_none());
}

#[test]
fn doctor_says_that_cursor_agent_starts_grok_build() {
    let report = report_with(Some(CursorLogin::GrokBuild));
    let line = cursor_login(&report).expect("a cursor login line");
    assert!(!line.ok);
    assert_eq!(line.fix, None, "a login does not fix it");
    assert!(line.text.contains("Grok Build"), "{}", line.text);
}
