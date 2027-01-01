//! The proof that the guard runs, before each session (ADR-0114 D8). Grok
//! Build drops a hook it cannot read with no message, and no hook runs before the
//! first prompt. So the first prompt is a code that Ralphy's own hook blocks.

use std::path::Path;
use std::process::Command;
use std::time::Duration;

use anyhow::{Context, Result};
use ralphy_adapter_support::{HeadlessCall, HeadlessRun};
use ralphy_core::HooksUnproven;
use ralphy_proc_util::GUARD_PROOF_ENV;

use crate::command::{headless, Launch, Session};
use crate::outcome::{limit_sentence, vendor_error};

/// How long the blocked prompt may take; it took 5 to 9 s.
const PROOF_LIMIT: Duration = Duration::from_secs(90);

/// The local-only setting that lets an unproven session go on.
const WAIVER_KEY: &str = "grok.run_without_guard_proof_i_understand_the_risk";

/// What the proof left.
#[derive(Debug)]
pub(crate) enum Proof {
    /// The session exists, and its hooks run.
    Proven,
    /// Not proven, and the operator lets the run go on, in a new session.
    Waived,
    /// The vendor refused to start for a reason of its own: no sign-in, a
    /// limit, or a model it does not have. No task may follow.
    Refused(HeadlessRun),
}

/// Start the session `id` of `launch` with a prompt that its hook must block.
pub(crate) fn prove(launch: Launch<'_>, id: &str, waiver: bool, log: &Path) -> Result<Proof> {
    let (code, answer) = (new_code(), new_code());
    let mut cmd = headless(launch, Session::New(id));
    cmd.env(GUARD_PROOF_ENV, format!("{code} {answer}"));
    let run = send(cmd, &code, log)?;
    match judge(&run, &answer) {
        Verdict::Proven => Ok(Proof::Proven),
        Verdict::Refused => Ok(Proof::Refused(run)),
        Verdict::Unproven(cause) => unproven(&cause, waiver),
    }
}

fn new_code() -> String {
    uuid::Uuid::new_v4().to_string()
}

fn send(cmd: Command, code: &str, log: &Path) -> Result<HeadlessRun> {
    HeadlessCall::new(cmd, code, PROOF_LIMIT, log)
        .run()
        .context(crate::SPAWN_ERR)
}

#[derive(Debug, PartialEq, Eq)]
enum Verdict {
    Proven,
    Refused,
    Unproven(String),
}

/// Read how the blocked prompt ended. Only the block of Ralphy's own hook, with
/// the code that only the hook got, is the proof.
fn judge(run: &HeadlessRun, answer: &str) -> Verdict {
    let error = vendor_error(&run.log);
    let blocked =
        error.is_some_and(|text| text.starts_with("Prompt blocked by") && text.contains(answer));
    if blocked && !run.exited_cleanly {
        return Verdict::Proven;
    }
    let refused = crate::auth::is_auth_error(&run.log)
        || limit_sentence(&run.log).is_some()
        || crate::model::refused_choice(&run.log).is_some();
    if refused {
        return Verdict::Refused;
    }
    Verdict::Unproven(match error {
        Some(text) => format!("Grok Build ended with: {text}"),
        None if run.timed_out => "the check did not end in time".to_owned(),
        None => "Grok Build did not run the hook".to_owned(),
    })
}

/// Stop the run, or go on with one event when the operator allowed it.
fn unproven(cause: &str, waiver: bool) -> Result<Proof> {
    if waiver {
        ralphy_core::emit::hooks_unproven_allowed(cause);
        return Ok(Proof::Waived);
    }
    let cause = format!(
        "{cause}. Fix the cause and start again. To run without this proof on this machine, \
         run `ralphy config set {WAIVER_KEY} true`"
    );
    Err(HooksUnproven { cause }.into())
}

#[cfg(test)]
mod tests {
    use super::*;

    const ANSWER: &str = "4f1c";

    fn ended(log: &str, exited_cleanly: bool) -> HeadlessRun {
        HeadlessRun {
            stdout: String::new(),
            log: log.to_owned(),
            exited_cleanly,
            timed_out: false,
            idle_killed: false,
            stopped: false,
            exit_code: Some(i32::from(!exited_cleanly)),
        }
    }

    #[test]
    fn only_the_block_with_the_answer_of_the_hook_is_a_proof() {
        let block = |why: &str| {
            format!("warning: a rule\nError: Prompt blocked by plugin/ralphy-guard/hooks: {why}")
        };
        let proven = ended(&block(ANSWER), false);
        assert_eq!(judge(&proven, ANSWER), Verdict::Proven);
        // Each of these is how a guard that does not work can end.
        let missing = "fail-closed hook 'ralphy' failed: command not found";
        for run in [
            ended(&block(missing), false),
            ended(&block(ANSWER), true),
            ended(
                r#"{"type":"result","subtype":"success","result":"4f1c"}"#,
                true,
            ),
            ended("", false),
        ] {
            let verdict = judge(&run, ANSWER);
            assert!(matches!(verdict, Verdict::Unproven(_)), "{verdict:?}");
        }
    }

    #[test]
    fn a_refusal_of_the_vendor_is_not_a_broken_guard() {
        for log in [
            "Error: Not signed in. To authenticate without a browser, run:",
            include_str!("../fixtures/limited.txt"),
            "Error: --effort/--reasoning-effort: unknown effort level 'silly'",
        ] {
            assert_eq!(judge(&ended(log, false), ANSWER), Verdict::Refused, "{log}");
        }
    }

    #[test]
    fn an_unproven_session_stops_the_run_unless_the_operator_allowed_it() {
        let refusal = unproven("no hook", false).expect_err("a stop");
        assert!(refusal.is::<HooksUnproven>());
        assert!(refusal.to_string().contains(WAIVER_KEY), "{refusal}");
        let allowed = unproven("no hook", true).expect("goes on");
        assert!(matches!(allowed, Proof::Waived));
    }
}
