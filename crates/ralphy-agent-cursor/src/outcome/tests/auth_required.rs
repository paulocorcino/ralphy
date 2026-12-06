use ralphy_adapter_support::{failed_run_stop, HeadlessRun, RunFacts, RunStop};

use crate::auth::is_cursor_auth_error;
use crate::model::model_refusal_stop;
use crate::CURSOR_AUTH_ERROR_MSG;

use super::{cursor_limit_note, fold_cursor_stream};

/// The stderr of `cursor-agent -p "say ok" --output-format stream-json` with no
/// stored login, captured on 2026-12-06 (Cursor Agent 2026.12.04): exit 1, empty
/// stdout. The text matches the refusal of a stale login in #1176.
const AUTH_REQUIRED_ERR: &str = include_str!("../../../fixtures/auth-required.err");
const MEASURED_EXIT: i32 = 1;

fn refused_run() -> HeadlessRun {
    HeadlessRun {
        stdout: String::new(),
        log: AUTH_REQUIRED_ERR.to_owned(),
        exited_cleanly: false,
        timed_out: false,
        idle_killed: false,
        stopped: false,
        exit_code: Some(MEASURED_EXIT),
    }
}

fn names_the_login_fix(msg: &str) -> bool {
    msg.contains("agent login")
}

#[test]
fn a_plan_refused_for_authentication_is_a_login_failure() {
    let r = refused_run();
    // The plan path's ladder when no plan landed: the Cursor stops that run first
    // (model refusal, then quota) must stay silent, so the login stop is reached.
    assert!(model_refusal_stop(&r.log, None).is_none());
    assert!(model_refusal_stop(&r.log, Some("composer-2.5")).is_none());
    assert!(cursor_limit_note(&fold_cursor_stream(&r.log)).is_none());
    let facts = RunFacts {
        exited_cleanly: false,
        ..RunFacts::from(&r)
    };
    assert_eq!(
        failed_run_stop(&facts, &r.log, is_cursor_auth_error),
        Some(RunStop::Auth)
    );
    assert!(names_the_login_fix(CURSOR_AUTH_ERROR_MSG));
}

#[test]
fn an_execute_refused_for_authentication_is_a_login_failure() {
    let r = refused_run();
    assert_eq!(
        failed_run_stop(&RunFacts::from(&r), &r.log, is_cursor_auth_error),
        Some(RunStop::Auth)
    );
    assert!(names_the_login_fix(CURSOR_AUTH_ERROR_MSG));
}
