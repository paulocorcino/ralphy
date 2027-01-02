//! The answer of `ralphy hook guard` to the vendor CLI that runs it.

use std::process::ExitCode;

use serde_json::Value;

use super::{antigravity, codex, decide_hook_input, grok, normalise_path, read_payload, tool_call};
use super::{GuardDecision, HookEnv, WorkflowRules};
use crate::cli::{GuardScope, GuardVendor};

/// Run the `hook guard` subcommand: read the payload from stdin, judge it,
/// and answer in the protocol of `vendor`. Claude and Grok Build read exit code 0
/// (allow) or 2 (deny, reason on stderr); the others read stdout and exit 0.
/// `scope` names the rules judged. With `cost_gate`, an allowed Bash call also
/// passes the verification-cost gate.
pub(crate) fn run_guard_hook(vendor: GuardVendor, scope: GuardScope, cost_gate: bool) -> ExitCode {
    let raw = read_stdin();
    let tool_dir = std::env::current_exe()
        .ok()
        .and_then(|p| p.parent().map(normalise_path))
        .unwrap_or_default();
    let process_cwd = std::env::current_dir().ok();
    let env = HookEnv {
        tool_dir,
        temp_dir: normalise_path(&std::env::temp_dir()),
        workflow: workflow_rules_of_this_session(),
        scope,
    };
    let fallback_cwd = process_cwd.as_deref();
    match vendor {
        GuardVendor::Antigravity => antigravity::answer(&raw, fallback_cwd, env),
        GuardVendor::Grok => claude_answer(match grok::decide(&raw, fallback_cwd, env) {
            GuardDecision::Deny(reason) => Some(reason),
            GuardDecision::Allow => None,
        }),
        GuardVendor::Claude => claude_answer(denial(&raw, fallback_cwd, env, cost_gate)),
        GuardVendor::Codex => codex::answer(denial(&raw, fallback_cwd, env, cost_gate).as_deref()),
    }
}

/// The hook payload on stdin. A read error leaves it empty or partial; both
/// are judged unreadable.
fn read_stdin() -> String {
    use std::io::Read;

    let mut raw = String::new();
    if std::io::stdin().read_to_string(&mut raw).is_err() {
        raw.clear();
    }
    raw
}

/// The reason to block a payload in the shape Claude sends, or `None` to let
/// it run.
fn denial(
    raw: &str,
    fallback_cwd: Option<&std::path::Path>,
    env: HookEnv,
    cost_gate: bool,
) -> Option<String> {
    match decide_hook_input(raw, fallback_cwd, env) {
        GuardDecision::Allow if cost_gate => cost_gate_reason(raw),
        GuardDecision::Allow => None,
        GuardDecision::Deny(reason) => Some(reason),
    }
}

/// Claude's answer: exit 2 with the reason on stderr blocks; exit 0 allows.
fn claude_answer(reason: Option<String>) -> ExitCode {
    match reason {
        Some(reason) => {
            eoutln!("BLOCKED by Ralphy guard: {reason}");
            ExitCode::from(2)
        }
        None => ExitCode::SUCCESS,
    }
}

/// The workflow rules are skipped only in a console the daemon marked, and the
/// push rule also in a run whose repo lets the agent push.
// ADR-0093 D3: the hook inherits the vendor CLI's environment, which a tool
// call cannot change.
fn workflow_rules_of_this_session() -> WorkflowRules {
    let console = std::env::var_os(ralphy_proc_util::GUARD_CONSOLE_ENV);
    workflow_rules_for(console.as_deref(), ralphy_proc_util::run_agent_may_push())
}

/// [`workflow_rules_of_this_session`] over the console mark and
/// the push choice of the run.
pub(super) fn workflow_rules_for(
    console: Option<&std::ffi::OsStr>,
    run_may_push: bool,
) -> WorkflowRules {
    match console {
        Some(v) if v == "1" => WorkflowRules::Skip,
        _ if run_may_push => WorkflowRules::SkipPush,
        _ => WorkflowRules::Apply,
    }
}

/// The steering message of the verification-cost gate for an allowed call, or
/// `None` to let it run. The gate judges Bash calls only, in execute sessions:
/// it denies re-paying a plan `## Verify` command already measured as
/// expensive while the plan still has real work open. Safety-neutral and
/// fail-open: any missing file or unknown cost allows.
pub(super) fn cost_gate_reason(raw: &str) -> Option<String> {
    let payload = read_payload(raw)?;
    let (tool_name, tool_input) = tool_call(&payload);
    if tool_name != "Bash" {
        return None;
    }
    evaluate_cmd_cost(&payload, tool_input)
}

/// The verification-cost gate over one allowed Bash call: consult the durable
/// cost knowledge under the project's `.ralphy/` and either deny (returning the
/// steering message) or stamp the command's start for the Post hook to time.
/// The project root comes from the payload's `cwd` (raw, NOT the lower-cased
/// [`GuardContext`](super::GuardContext) form — this one is used for file
/// IO); missing plan or state degrades to allow.
fn evaluate_cmd_cost(payload: &Value, tool_input: &Value) -> Option<String> {
    let command = tool_input.get("command").and_then(Value::as_str)?;
    let root = project_root(payload)?;
    let plan_md = std::fs::read_to_string(root.join(".ralphy").join("plan.md")).ok()?;
    let state = ralphy_core::cmdcost::load(&root);
    match ralphy_core::cmdcost::decide(command, &plan_md, &state) {
        ralphy_core::cmdcost::CostDecision::Deny(reason) => Some(reason),
        ralphy_core::cmdcost::CostDecision::Allow => {
            ralphy_core::cmdcost::note_start(&root, command, &plan_md);
            None
        }
    }
}

/// The project root for hook file IO: the payload's `cwd` (the agent session
/// runs in the project directory), falling back to the process cwd.
pub(crate) fn project_root(payload: &Value) -> Option<std::path::PathBuf> {
    payload
        .get("cwd")
        .and_then(Value::as_str)
        .map(std::path::PathBuf::from)
        .or_else(|| std::env::current_dir().ok())
}
