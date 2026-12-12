//! The `ralphy hook guard` `PreToolUse` safety hook.
//!
//! Claude Code runs this before every Bash/PowerShell/Edit/Write/MultiEdit/
//! `NotebookEdit` call. The loop runs with --dangerously-skip-permissions, so this
//! hook is the main guardrail against a destructive command — but it is a
//! best-effort deny-list, not a sandbox: a creative command line can slip past.
//!
//! The Claude, Antigravity and Codex adapters install this hook. The other
//! vendor CLIs have no blocking `PreToolUse`, so their safety rests on the
//! isolated run branch and the self-review (see README "Command guardrails").
//!
//! A recursive delete inside the worktree or the system temp dir is allowed
//! ([`delete`]); a target that escapes both — an absolute path elsewhere, `..`,
//! `~`, or an unresolvable `$VAR`/`%VAR%` — is blocked.
//!
//! The guard judges what a segment runs, not its first word
//! ([`wrappers`]): it reads past `sudo`, `env`, `time`, `nice` and `nohup`,
//! and judges the script of `bash|sh|zsh -c`, `cmd /c|/k` and
//! `powershell|pwsh -Command` as a command of its own, up to three shells
//! deep. A deeper script, an encoded PowerShell command, and a recursive
//! delete behind `xargs` (its targets come from the input) are denied.
//! Still not read: `find … -exec`, `$(…)` command substitution, and aliases
//! or functions the session defines.
//!
//! `git worktree` is judged by its subcommand: `list` runs, and `add` runs
//! when its target is inside the primary ([`worktree`]). An interactive
//! Claude or Codex console runs the guard with `--scope worktree`: only that
//! rule and the native worktree tool are judged there.
//!
//! Protocol: exit 2 (reason to stderr) to block; exit 0 to allow. Antigravity
//! reads its payload and answers its protocol in [`antigravity`]; Codex reads
//! a JSON block line ([`codex`]). [`evaluate_guard`] is pure over the tool
//! call and a [`GuardContext`], except that a `git worktree add` reads the
//! primary and its settings.

use serde_json::Value;

use crate::cli::GuardScope;

mod answer;
mod antigravity;
mod codex;
mod delete;
mod rules;
mod worktree;
mod wrappers;

#[cfg(test)]
use answer::{cost_gate_reason, workflow_rules_for};
pub(crate) use answer::{project_root, run_guard_hook};

use delete::{classify_delete, dotnet_delete_target, first_disallowed_target};
pub(crate) use rules::WorkflowRules;
use rules::{denied_by_rules, denied_by_the_worktree_rule};
use wrappers::{Runs, Shell};

/// How many shells inside shells (`bash -c "bash -c …"`) the guard reads.
/// A deeper script is denied: it is not something an agent needs.
const MAX_NESTING: usize = 3;

/// The decision returned by [`evaluate_guard`].
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) enum GuardDecision {
    Allow,
    Deny(String),
}

/// The environment [`evaluate_guard`] judges against. All paths are
/// pre-normalised via [`normalise_path`], so the pure evaluation logic never
/// touches the filesystem.
pub(crate) struct GuardContext {
    /// The Ralphy binary's parent directory (writes here are blocked).
    pub tool_dir: String,
    /// The hook invocation's working directory — the agent's worktree.
    /// Recursive deletes under it are allowed.
    pub cwd: String,
    /// The system temp directory. Recursive deletes under it are allowed.
    pub temp_dir: String,
    /// Whether the workflow rules apply to this session.
    pub workflow: WorkflowRules,
    /// The rules judged: every rule, or only the worktree rule.
    pub scope: GuardScope,
}

/// What the hook process knows before it reads the payload, in the
/// [`GuardContext`] form.
pub(crate) struct HookEnv {
    pub tool_dir: String,
    pub temp_dir: String,
    pub workflow: WorkflowRules,
    pub scope: GuardScope,
}

impl HookEnv {
    /// The context of a payload whose worktree is `cwd`.
    fn context(self, cwd: String) -> GuardContext {
        GuardContext {
            tool_dir: self.tool_dir,
            cwd,
            temp_dir: self.temp_dir,
            workflow: self.workflow,
            scope: self.scope,
        }
    }
}

/// Evaluate whether a `PreToolUse` call should be allowed or denied.
///
/// `tool_name` is the `tool_name` field from the hook payload.
/// `tool_input` is the `tool_input` object.
pub(crate) fn evaluate_guard(
    tool_name: &str,
    tool_input: &Value,
    ctx: &GuardContext,
) -> GuardDecision {
    if ctx.scope == GuardScope::Worktree {
        return evaluate_worktree_scope(tool_name, tool_input, ctx);
    }
    match tool_name {
        // On Windows a session also runs commands with its `PowerShell` tool,
        // whose input is a `command` like Bash's (measured on Claude Code
        // 2.1.316, #810). The rules are case-insensitive and know PowerShell.
        "Bash" => evaluate_tool_command(tool_input, ctx, Shell::Posix),
        "PowerShell" => evaluate_tool_command(tool_input, ctx, Shell::PowerShell),
        "Edit" | "Write" | "MultiEdit" | "NotebookEdit" => evaluate_file_write(tool_input, ctx),
        "EnterWorktree" => evaluate_enter_worktree(tool_input),
        _ => GuardDecision::Allow,
    }
}

/// Why a console's guard refuses a `git worktree` command: it names what
/// the agent may do instead.
const CONSOLE_WORKTREE_REASON: &str = "a worktree outside the project folder is blocked; \
     create or move it inside the project (for example .claude/worktrees/<name>). \
     Removing a worktree with --force, or one that holds a linked folder, is left to Ralphy";

/// The guard of a console: only `git worktree` in a command, and the native
/// worktree tool. Every other call runs.
// ADR-0100 D15.
fn evaluate_worktree_scope(
    tool_name: &str,
    tool_input: &Value,
    ctx: &GuardContext,
) -> GuardDecision {
    match tool_name {
        "Bash" | "PowerShell" => {
            let cmd = tool_input.get("command").and_then(Value::as_str);
            match cmd.and_then(|cmd| denied_by_the_worktree_rule(cmd, ctx)) {
                Some(_) => GuardDecision::Deny(CONSOLE_WORKTREE_REASON.to_owned()),
                None => GuardDecision::Allow,
            }
        }
        "EnterWorktree" => evaluate_enter_worktree(tool_input),
        _ => GuardDecision::Allow,
    }
}

/// Claude's `EnterWorktree` makes its tree at `<primary>/.claude/worktrees/<name>`,
/// so it is allowed unless its name would climb out of that folder.
// ADR-0100 D4: the tool has no path and always creates inside the primary.
fn evaluate_enter_worktree(tool_input: &Value) -> GuardDecision {
    let name = tool_input.get("name").and_then(Value::as_str).unwrap_or("");
    if name.contains(['/', '\\']) || name.contains("..") {
        return GuardDecision::Deny(format!("a worktree name may not be a path ({name})"));
    }
    GuardDecision::Allow
}

/// What one command is judged against: the context, the shell that runs it,
/// and how many shells are around it.
#[derive(Clone, Copy)]
struct Judge<'a> {
    ctx: &'a GuardContext,
    shell: Shell,
    depth: usize,
}

/// Deny-list for the command of a Bash or PowerShell call, plus path-aware
/// recursive-delete handling.
fn evaluate_tool_command(tool_input: &Value, ctx: &GuardContext, shell: Shell) -> GuardDecision {
    let cmd = tool_input
        .get("command")
        .and_then(Value::as_str)
        .unwrap_or("");
    if cmd.trim().is_empty() {
        return GuardDecision::Allow;
    }
    evaluate_command(
        cmd,
        Judge {
            ctx,
            shell,
            depth: 0,
        },
    )
}

/// Judge one command line: the deny rules over its whole text, then each of
/// its segments.
fn evaluate_command(cmd: &str, judge: Judge<'_>) -> GuardDecision {
    if let Some(why) = denied_by_rules(cmd, judge.ctx) {
        return GuardDecision::Deny(why);
    }
    if let Some(tok) = dotnet_delete_target(cmd, judge.ctx) {
        return GuardDecision::Deny(format!(
            "recursive delete outside the worktree/temp is blocked ({tok})"
        ));
    }
    for segment in cmd.split(['\n', ';', '&', '|']) {
        let decision = evaluate_segment(segment, judge);
        if decision != GuardDecision::Allow {
            return decision;
        }
    }
    GuardDecision::Allow
}

/// Judge one segment by what it runs once its wrapper words are skipped.
fn evaluate_segment(segment: &str, judge: Judge<'_>) -> GuardDecision {
    let tokens = shell_tokens(segment);
    match wrappers::what_runs(&tokens) {
        Runs::Script(..) if judge.depth >= MAX_NESTING => {
            GuardDecision::Deny("a shell nested this deep cannot be judged".into())
        }
        Runs::Script(script, shell) => evaluate_command(
            &script,
            Judge {
                shell,
                depth: judge.depth + 1,
                ..judge
            },
        ),
        Runs::Unreadable => GuardDecision::Deny("an encoded command cannot be judged".into()),
        Runs::FromInput(args) => evaluate_from_input(args, judge.shell),
        Runs::Command(words) => evaluate_words(words, tokens.len(), judge),
    }
}

/// `xargs` runs its command with arguments from the input, which the guard
/// cannot see: a recursive delete there is denied wherever it points.
fn evaluate_from_input(args: &[String], shell: Shell) -> GuardDecision {
    if (0..args.len()).any(|at| classify_delete(&args[at..], shell).is_some()) {
        return GuardDecision::Deny(
            "a recursive delete with targets from the input (xargs) is blocked".into(),
        );
    }
    GuardDecision::Allow
}

/// Judge a command by its words. When wrapper words were skipped (`words`
/// is shorter than the segment), the deny rules read the command again: the
/// `format` rule looks only at the start of a command.
fn evaluate_words(words: &[String], segment_len: usize, judge: Judge<'_>) -> GuardDecision {
    if words.len() < segment_len {
        if let Some(why) = denied_by_rules(&words.join(" "), judge.ctx) {
            return GuardDecision::Deny(why);
        }
    }
    match first_disallowed_target(words, judge) {
        Some(tok) => GuardDecision::Deny(format!(
            "recursive delete outside the worktree/temp is blocked ({tok})"
        )),
        None => GuardDecision::Allow,
    }
}

/// Quote-aware whitespace tokeniser — just enough shell/PowerShell lexing to
/// pull path arguments (possibly containing spaces) out of a delete command.
/// Inside double quotes `\"` is a `"`, so the script of
/// `bash -c "bash -c \"…\""` keeps its inner quotes; a backslash anywhere
/// else is kept, so a Windows path is read as it is written.
fn shell_tokens(segment: &str) -> Vec<String> {
    let mut out = Vec::new();
    let mut cur = String::new();
    let mut quote: Option<char> = None;
    let mut chars = segment.chars().peekable();
    while let Some(c) = chars.next() {
        match (quote, c) {
            (Some('"'), '\\') if chars.peek() == Some(&'"') => {
                cur.push('"');
                chars.next();
            }
            (Some(q), c) if c == q => quote = None,
            (None, '\'' | '"') => quote = Some(c),
            (None, c) if c.is_whitespace() => end_token(&mut out, &mut cur),
            (_, c) => cur.push(c),
        }
    }
    end_token(&mut out, &mut cur);
    out
}

/// Close the token being read: move `cur` into `out` unless it is empty.
fn end_token(out: &mut Vec<String>, cur: &mut String) {
    if !cur.is_empty() {
        out.push(std::mem::take(cur));
    }
}

/// Deny-list for file-write tools.
fn evaluate_file_write(tool_input: &Value, ctx: &GuardContext) -> GuardDecision {
    // NotebookEdit names its file `notebook_path`.
    let path = tool_input
        .get("file_path")
        .or_else(|| tool_input.get("notebook_path"))
        .and_then(Value::as_str)
        .unwrap_or("");
    if path.trim().is_empty() {
        return GuardDecision::Allow;
    }

    let p = path.replace('\\', "/").to_lowercase();

    let blocked = [
        "/.git/",
        "/.env",
        "/secrets",
        "/credentials",
        "/id_rsa",
        ".pem",
        ".pfx",
    ];
    for b in &blocked {
        if p.contains(b) {
            return GuardDecision::Deny(format!("writing to a protected path ({path})"));
        }
    }

    let tool_dir = ctx.tool_dir.trim_end_matches('/');
    if !tool_dir.is_empty() && p.starts_with(&format!("{tool_dir}/")) {
        return GuardDecision::Deny(format!(
            "writing to Ralphy's own tooling is not allowed ({path})"
        ));
    }

    GuardDecision::Allow
}

/// Normalise a path for use in [`GuardContext`]: `\` → `/`, no trailing
/// slash, and lower-case on Windows only.
fn normalise_path(dir: &std::path::Path) -> String {
    let p = dir.to_string_lossy().replace('\\', "/");
    let p = p.trim_end_matches('/');
    if cfg!(windows) {
        p.to_lowercase()
    } else {
        p.to_owned()
    }
}

/// Parse a hook payload and judge it. Input the guard cannot read — empty,
/// blank, not JSON, a JSON root that is not an object, no `tool_name`, or a
/// judged tool without its string `command` or path — is a deny: the guard
/// fails closed. A readable payload is judged by the rules, so a tool the
/// guard does not know is allowed.
///
/// `fallback_cwd` stands in for a payload without `cwd`.
// ADR-0072 D6.
pub(crate) fn decide_hook_input(
    raw: &str,
    fallback_cwd: Option<&std::path::Path>,
    env: HookEnv,
) -> GuardDecision {
    let Some(payload) = read_payload(raw) else {
        let what = if raw.trim().is_empty() {
            "empty input"
        } else {
            "not JSON"
        };
        return GuardDecision::Deny(format!("could not read the tool call: {what}"));
    };
    let (tool_name, tool_input) = tool_call(&payload);
    if let Some(what) = unreadable_shape(&payload, tool_name, tool_input) {
        return GuardDecision::Deny(format!("could not read the tool call: {what}"));
    }
    // The hook payload's `cwd` is the agent's worktree; fall back to the
    // process cwd (hooks run in the project directory).
    let cwd = payload
        .get("cwd")
        .and_then(Value::as_str)
        .map(|s| normalise_path(std::path::Path::new(s)))
        .or_else(|| fallback_cwd.map(normalise_path))
        .unwrap_or_default();
    let ctx = env.context(cwd);
    evaluate_guard(tool_name, tool_input, &ctx)
}

/// The payload as a JSON object, or `None` when it is not one.
fn read_payload(raw: &str) -> Option<Value> {
    if raw.trim().is_empty() {
        return None;
    }
    serde_json::from_str::<Value>(raw)
        .ok()
        .filter(Value::is_object)
}

/// What is missing from a payload whose fields the rules need. The settings
/// matcher sends only the tools the guard judges, so a call without a
/// `tool_name`, or one of those tools without its string `command` or path,
/// is a shape the guard cannot read, not a call with nothing to judge.
fn unreadable_shape(payload: &Value, tool_name: &str, tool_input: &Value) -> Option<&'static str> {
    if !payload.get("tool_name").is_some_and(Value::is_string) {
        return Some("no tool_name");
    }
    let has_str = |key: &str| tool_input.get(key).is_some_and(Value::is_string);
    match tool_name {
        "Bash" | "PowerShell" if !has_str("command") => Some("no command"),
        "Edit" | "Write" | "MultiEdit" if !has_str("file_path") => Some("no file_path"),
        "NotebookEdit" if !has_str("file_path") && !has_str("notebook_path") => {
            Some("no notebook_path")
        }
        _ => None,
    }
}

fn tool_call(payload: &Value) -> (&str, &Value) {
    let tool_name = payload
        .get("tool_name")
        .and_then(Value::as_str)
        .unwrap_or("");
    (tool_name, payload.get("tool_input").unwrap_or(&Value::Null))
}

#[cfg(test)]
mod tests;
