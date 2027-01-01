//! The guard for a `beforeShellExecution` payload of `cursor-agent`: the
//! command is in `command`, and `cwd` is empty in a headless session, where
//! `workspace_roots` names the folder (measured with 2026.12.29). The answer
//! is one JSON line on stdout with a `permission`, and the exit code is 0.
// ADR-0100 D4a.

use std::path::Path;
use std::process::ExitCode;

use serde_json::{json, Value};

use super::{evaluate_guard, normalise_path, read_payload, GuardDecision, HookEnv};

/// The Claude tool whose rules judge the command: on Windows the guard runs
/// only where Cursor uses PowerShell (ADR-0042 D20).
const SHELL_TOOL: &str = if cfg!(windows) { "PowerShell" } else { "Bash" };

/// Judge the payload `raw` and print the answer Cursor reads.
pub(super) fn answer(raw: &str, fallback_cwd: Option<&Path>, env: HookEnv) -> ExitCode {
    outln!("{}", reply(&decide(raw, fallback_cwd, env)));
    ExitCode::SUCCESS
}

/// The decision as the JSON line Cursor reads.
pub(super) fn reply(decision: &GuardDecision) -> String {
    match decision {
        GuardDecision::Allow => json!({ "permission": "allow" }),
        GuardDecision::Deny(reason) => {
            let message = format!("BLOCKED by Ralphy guard: {reason}");
            json!({ "permission": "deny", "user_message": message, "agent_message": message })
        }
    }
    .to_string()
}

/// Judge one payload. One without its `command` is denied.
pub(super) fn decide(raw: &str, fallback_cwd: Option<&Path>, env: HookEnv) -> GuardDecision {
    let payload = read_payload(raw);
    let command = payload.as_ref().and_then(|p| p.get("command")?.as_str());
    let (Some(payload), Some(command)) = (&payload, command) else {
        return GuardDecision::Deny("could not read the tool call: no command".into());
    };
    let cwd = match folder(payload) {
        Some(folder) => normalise_path(Path::new(folder)),
        None => fallback_cwd.map_or_default(normalise_path),
    };
    let input = json!({ "command": command });
    evaluate_guard(SHELL_TOOL, &input, &env.context(cwd))
}

/// The folder the command runs in: `cwd`, or the first workspace folder.
fn folder(payload: &Value) -> Option<&str> {
    let cwd = payload.get("cwd").and_then(Value::as_str);
    cwd.filter(|cwd| !cwd.trim().is_empty())
        .or_else(|| payload.get("workspace_roots")?.get(0)?.as_str())
}
