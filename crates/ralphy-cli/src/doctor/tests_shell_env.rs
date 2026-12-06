use super::shell_env::{ReplyState, ShellEnvReply};
use super::*;

fn report_for(reply: ShellEnvReply) -> DoctorReport {
    let facts = MachineFacts {
        shell_env: Some(reply),
        ..MachineFacts::default()
    };
    evaluate(&facts, false)
}

fn shell_line(report: &DoctorReport) -> &ToolLine {
    report
        .tools
        .iter()
        .find(|t| t.tool == Tool::ShellEnv)
        .expect("a shell environment line")
}

#[test]
fn doctor_lists_the_added_names_without_values() {
    let reply: ShellEnvReply =
        serde_json::from_str(r#"{"state":"resolved","reason":null,"names":["A","B"]}"#)
            .expect("the reply of the daemon");
    let report = report_for(reply);
    let line = shell_line(&report);
    assert!(line.ok);
    assert!(!line.required);
    assert!(
        line.text.contains('A') && line.text.contains('B'),
        "{}",
        line.text
    );
}

#[test]
fn doctor_warns_with_the_resolve_reason() {
    let report = report_for(ShellEnvReply {
        state: ReplyState::Failed,
        reason: Some("the login shell timed out".to_owned()),
        names: Vec::new(),
    });
    let line = shell_line(&report);
    assert!(!line.ok);
    assert!(!line.required, "a failure is a warning");
    assert!(
        line.text.contains("the login shell timed out"),
        "{}",
        line.text
    );
}

#[test]
fn doctor_says_nothing_when_the_daemon_does_not_use_it() {
    let report = report_for(ShellEnvReply {
        state: ReplyState::NotUsed,
        reason: None,
        names: Vec::new(),
    });
    assert!(!report.tools.iter().any(|t| t.tool == Tool::ShellEnv));
}
