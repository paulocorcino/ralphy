use super::*;
use std::collections::HashMap;
use std::ffi::OsStr;

/// The call of `session` with this model and effort.
fn call(model: Option<&str>, effort: Option<&str>, session: Session<'_>) -> Command {
    let install = Install {
        program: "/bin/agent-host".into(),
        home: "/data/grok-root".into(),
    };
    let launch = Launch {
        install: &install,
        plugin: Path::new("/run/guard"),
        work_dir: Path::new("/repo"),
        model,
        effort,
    };
    headless(launch, session)
}

fn args(cmd: &Command) -> Vec<&str> {
    cmd.get_args().map(|a| a.to_str().expect("text")).collect()
}

#[test]
fn a_run_is_one_headless_call_with_no_shared_service() {
    let cmd = call(None, None, Session::New("id-1"));
    assert_eq!(
        args(&cmd),
        [
            "-p",
            "--output-format",
            "stream-json",
            "--always-approve",
            "--no-leader",
            "--deny",
            "Bash(git push*)",
            "--plugin-dir",
            "/run/guard",
            "--session-id",
            "id-1",
        ]
    );
    assert_eq!(cmd.get_current_dir(), Some(Path::new("/repo")));
}

#[test]
fn the_model_the_effort_and_the_session_to_go_on_with_are_flags() {
    let cmd = call(Some("grok-4.7"), Some("high"), Session::Resume("id-1"));
    let args = args(&cmd);
    assert_eq!(
        args[args.len() - 6..],
        ["--model", "grok-4.7", "--effort", "high", "--resume", "id-1"]
    );
}

#[test]
fn a_run_keeps_the_setup_of_the_operator_out() {
    let cmd = call(None, None, Session::New("id-1"));
    let env: HashMap<&OsStr, Option<&OsStr>> = cmd.get_envs().collect();
    let value = |name: &str| env.get(OsStr::new(name)).copied().flatten();
    assert_eq!(value("GROK_HOME"), Some(OsStr::new("/data/grok-root")));
    for name in [
        "GROK_CLAUDE_HOOKS_ENABLED",
        "GROK_CLAUDE_MCPS_ENABLED",
        "GROK_CURSOR_RULES_ENABLED",
        "GROK_MEMORY",
        "GROK_TELEMETRY_TRACE_UPLOAD",
    ] {
        assert_eq!(value(name), Some(OsStr::new("0")), "{name}");
    }
    for name in ["DISABLE_TELEMETRY", "GROK_DISABLE_AUTOUPDATER"] {
        assert_eq!(value(name), Some(OsStr::new("1")), "{name}");
    }
    assert!(!env.contains_key(OsStr::new("GROK_FOLDER_TRUST")));
    #[cfg(windows)]
    assert_eq!(env.get(OsStr::new("SHELL")), Some(&None), "no git-bash");
}

#[test]
fn the_highest_effort_of_ralphy_is_the_highest_of_grok_build() {
    assert_eq!(effort_level("max"), "xhigh");
    assert_eq!(effort_level("low"), "low");
}
