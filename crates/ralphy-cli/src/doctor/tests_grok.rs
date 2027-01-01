use super::*;
use ralphy_agent_grok::GrokLogin;
use ralphy_proc_util::grok::ProductError;

fn login_line(login: Option<GrokLogin>) -> Option<ToolLine> {
    let facts = MachineFacts {
        agents: vec![(Agent::Grok, "grok 2.0.31".to_owned())],
        grok_login: login,
        ..MachineFacts::default()
    };
    let tools = evaluate(&facts, false).tools;
    tools.into_iter().find(|t| t.name == "grok login")
}

#[test]
fn doctor_warns_about_a_grok_that_cannot_work_and_names_the_fix() {
    let cursor = ProductError::CursorCli("/bin/cursor-agent".into());
    // (the login, ok, the fix, a part of the text)
    let rows = [
        (GrokLogin::LoggedIn, true, None, "logged in"),
        (
            GrokLogin::LoggedOut,
            false,
            Some("grok login"),
            "not logged in",
        ),
        (
            GrokLogin::NotSupported(cursor),
            false,
            None,
            "Install Grok Build",
        ),
    ];
    for (login, ok, fix, text) in rows {
        let line = login_line(Some(login)).expect("a grok login line");
        assert_eq!((line.ok, line.fix.as_deref()), (ok, fix), "{}", line.text);
        assert!(line.text.contains(text), "{}", line.text);
        assert!(!line.required, "a warning, never a failure");
    }
    assert!(login_line(None).is_none(), "no Grok Build, no line");
}
