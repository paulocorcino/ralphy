//! The guard for a `PreToolUse` payload of Grok Build. Its shape is Claude's,
//! with the vendor's own tool names, and the answer is Claude's too: exit code
//! 2 blocks (measured with 2.0.31).
// ADR-0114 D7.

use std::path::Path;
use std::sync::LazyLock;

use regex::Regex;
use serde_json::Value;

use super::{decide_hook_input, read_payload, GuardDecision, HookEnv};
use crate::cli::GuardScope;

/// The Claude tool whose rules judge the shell: Grok Build runs `PowerShell` on
/// Windows.
const SHELL_TOOL: &str = if cfg!(windows) { "PowerShell" } else { "Bash" };

/// The vendor's commands that change the operator's sign-in or program.
// ADR-0114 D14.
static OWN_COMMAND: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(concat!(
        r#"(?im)(?:^|[;&|(])[\s&"']*(?:[^\s;&|"']*[/\\])?"#,
        r#"(?:grok|agent-host|cursor-agent|agent)(?:\.exe|\.cmd)?["']?"#,
        r"\s+(?:login|logout|update)\b",
    ))
    .expect("a valid regex")
});

/// Judge the payload `raw`. One that cannot be read is refused.
pub(super) fn decide(raw: &str, fallback_cwd: Option<&Path>, env: HookEnv) -> GuardDecision {
    let Some(mut payload) = read_payload(raw) else {
        return decide_hook_input(raw, fallback_cwd, env);
    };
    let command = payload.pointer("/tool_input/command");
    let command = command.and_then(Value::as_str).unwrap_or_default();
    // A console is the operator's own.
    if env.scope == GuardScope::All && OWN_COMMAND.is_match(command) {
        let reason = "a run does not change the sign-in or the version of Grok Build";
        return GuardDecision::Deny(reason.into());
    }
    if let Some(Value::String(name)) = payload.get_mut("tool_name") {
        claude_name(name).clone_into(name);
    }
    decide_hook_input(&payload.to_string(), fallback_cwd, env)
}

fn claude_name(tool: &str) -> &'static str {
    match tool {
        "search_replace" => "Edit",
        "write" => "Write",
        // `run_terminal_command`. The matcher sends no other tool, so a name
        // that is not known is judged as a command, and refused without one.
        _ => SHELL_TOOL,
    }
}
