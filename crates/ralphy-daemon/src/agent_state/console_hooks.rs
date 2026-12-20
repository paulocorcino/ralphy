//! The hook commands a console is given: the `-c` arguments of a Codex
//! console, the settings file of a Claude console, and the check of the
//! Claude hook command the daemon runs at start.

use std::path::{Path, PathBuf};
use std::sync::OnceLock;

use ralphy_proc_util::hook_form::{HookCheck, HookCommand};
use serde_json::Value;

use crate::session::Agent;

/// The arguments that give a Codex console its status hooks (ADR-0085 D2),
/// each running this ralphy program with `hook status codex`, and the guard
/// of `git worktree` (ADR-0100 D15).
pub fn codex_console_hook_args() -> Vec<String> {
    let exe = PathBuf::from(crate::dispatch::ralphy_exe());
    ralphy_proc_util::hook_form::codex_worktree_guarded_hook_args(
        &exe,
        &ralphy_proc_util::hook_form::CODEX_STATUS_EVENTS,
    )
}

/// The command that checks the hook of a Codex console: the program and the
/// arguments its hooks run. `ralphy doctor` runs it.
pub fn codex_check_hook() -> HookCommand {
    let exe = PathBuf::from(crate::dispatch::ralphy_exe());
    ralphy_proc_util::hook_form::codex_check_hook(&exe)
}

/// The command that checks the hook of a Copilot console: the program and the
/// arguments its plugin runs. `ralphy doctor` runs it.
pub fn copilot_check_hook() -> HookCommand {
    let exe = PathBuf::from(crate::dispatch::ralphy_exe());
    ralphy_proc_util::hook_form::copilot_check_hook(&exe)
}

// The same list is in `ralphy-agent-claude/src/settings.rs`, and it stays
// two copies: the daemon imports no adapter crate (ADR-0059 §5). The shared
// fixture `hook_events.json` holds them equal.
// jscpd:ignore-start
/// The hook events of a Claude console and their matchers, the same list the
/// adapter registers (ADR-0059 §4, ADR-0085 D7), and none of the ones it
/// rejected. Pinned by the adapter's `tests/fixtures/hook_events.json`.
const CONSOLE_HOOK_EVENTS: [(&str, &str); 10] = [
    ("SessionStart", ""),
    ("UserPromptSubmit", ""),
    ("PreToolUse", "*"),
    ("PostToolUse", "*"),
    ("PermissionRequest", "*"),
    ("Elicitation", "*"),
    ("ElicitationResult", "*"),
    ("Stop", ""),
    ("StopFailure", ""),
    ("SubagentStop", ""),
];
// jscpd:ignore-end

/// The tools a Claude console's guard judges: the shells and the native
/// worktree tool (ADR-0100 D15).
const CONSOLE_GUARD_MATCHER: &str = "Bash|PowerShell|EnterWorktree";

/// The console's settings document: the hook set on every event, each
/// running `hook`, and `guard` on `PreToolUse` for the worktree tools. The
/// caller builds both from the Claude Code version, so each entry has the
/// form that version runs.
///
/// # Panics
///
/// Never: a JSON value of string keys always serializes.
pub fn console_settings_json(hook: &HookCommand, guard: &HookCommand) -> String {
    let command = hook.entry();
    let hooks: serde_json::Map<String, Value> = CONSOLE_HOOK_EVENTS
        .iter()
        .map(|(event, matcher)| {
            let mut entry = vec![serde_json::json!({
                "matcher": matcher,
                "hooks": [ command.clone() ]
            })];
            if *event == "PreToolUse" {
                entry.push(serde_json::json!({
                    "matcher": CONSOLE_GUARD_MATCHER,
                    "hooks": [ guard.entry() ]
                }));
            }
            (event.to_string(), Value::Array(entry))
        })
        .collect();
    let settings = serde_json::json!({ "hooks": hooks });
    serde_json::to_string_pretty(&settings).expect("settings serialize")
}

/// The hook command of a Claude console that runs `claude`: this ralphy
/// program with `hook status`, in the form the version of `claude` runs. The
/// console launch, the start check and `ralphy doctor` all use it, so the
/// check answers for the command a console gets.
pub fn console_hook(claude: &Path) -> HookCommand {
    let exe = PathBuf::from(crate::dispatch::ralphy_exe());
    ralphy_proc_util::hook_form::claude_hook(claude, &exe, &["hook", "status"])
}

/// The guard command of a Claude console that runs `claude`: this ralphy
/// program with `hook guard --scope worktree`, in the form that version runs.
pub fn console_guard_hook(claude: &Path) -> HookCommand {
    let exe = PathBuf::from(crate::dispatch::ralphy_exe());
    let args = ["hook", "guard", "--scope", "worktree"];
    ralphy_proc_util::hook_form::claude_hook(claude, &exe, &args)
}

/// The result of the hook check this daemon ran at start.
static START_CHECK: OnceLock<HookCheck> = OnceLock::new();

/// Run the Claude console hook command, in the form a console would get,
/// once with a test event, and keep the result. Blocking: the daemon runs it
/// on a background thread at start.
pub fn run_start_check() {
    let claude = Agent::Claude
        .locate_program()
        .unwrap_or_else(|| PathBuf::from("claude"));
    let hook = console_hook(&claude);
    let home = ralphy_proc_util::home_dir();
    let result = start_check(&hook, home.as_deref());
    // A second call keeps the first result: the check runs once per daemon.
    let _first = START_CHECK.set(result);
}

/// Run the check and log one line when it fails.
pub(super) fn start_check(hook: &HookCommand, home: Option<&Path>) -> HookCheck {
    let result =
        ralphy_proc_util::hook_form::check(hook, ralphy_proc_util::hook_form::CHECK_LIMIT, home);
    if let HookCheck::Failed { cause } = &result {
        tracing::warn!("the Claude console hook command failed its check: {cause}");
    }
    result
}

/// The cause of a failed start check, or `None` when it passed, was not
/// run, or has not finished.
pub fn start_check_failure() -> Option<String> {
    match START_CHECK.get()? {
        HookCheck::Failed { cause } => Some(cause.clone()),
        HookCheck::Ok | HookCheck::NotChecked { .. } => None,
    }
}
