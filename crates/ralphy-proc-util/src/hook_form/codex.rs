//! The Codex hook helpers: the launch arguments, the command line and the
//! project check.

use std::path::Path;

use super::{shell_quote, HookCommand, HookForm};

/// The flag without which Codex runs no hook at all, and says nothing about
/// it.
pub const CODEX_HOOK_TRUST_FLAG: &str = "--dangerously-bypass-hook-trust";

/// The arguments that give Codex the status hooks at launch: the trust flag,
/// then one `-c hooks.<Event>=[...]` per event of `status_events`, each
/// running `<exe> hook status codex`. The caller puts them on the same side
/// of `exec` as its other `-c`: Codex drops a `-c` list given before `exec`
/// when another one follows it.
pub fn codex_hook_args(exe: &Path, status_events: &[&str]) -> Vec<String> {
    let status = codex_hook_command(exe);
    let mut args = vec![CODEX_HOOK_TRUST_FLAG.to_owned()];
    for event in status_events {
        args.extend(codex_event_args(event, &[&status]));
    }
    args
}

/// The `-c hooks.<event>=[...]` pair that runs `commands` on `event`.
fn codex_event_args(event: &str, commands: &[&String]) -> [String; 2] {
    let hooks: Vec<String> = commands
        .iter()
        .map(|c| format!("{{type=\"command\",command={}}}", toml_basic_string(c)))
        .collect();
    [
        "-c".to_owned(),
        format!("hooks.{event}=[{{hooks=[{}]}}]", hooks.join(",")),
    ]
}

/// The Codex event the guard runs on.
const GUARD_EVENT: &str = "PreToolUse";

/// [`codex_hook_args`] with the guard first in the one `PreToolUse` value:
/// Codex keeps one `-c` value per event, so a second `-c` for the same event
/// would replace the first.
pub fn codex_guarded_hook_args(exe: &Path, status_events: &[&str]) -> Vec<String> {
    hook_args_with_guard(exe, status_events, &codex_guard_command(exe))
}

/// [`codex_guarded_hook_args`] with a guard that judges only `git worktree`:
/// the hooks of an interactive console.
pub fn codex_worktree_guarded_hook_args(exe: &Path, status_events: &[&str]) -> Vec<String> {
    let guard = codex_command_line(
        exe,
        cfg!(windows),
        "hook guard --vendor codex --scope worktree",
    );
    hook_args_with_guard(exe, status_events, &guard)
}

/// The status hooks of `status_events`, with `guard` first on the guard event.
fn hook_args_with_guard(exe: &Path, status_events: &[&str], guard: &String) -> Vec<String> {
    let status = codex_hook_command(exe);
    let mut args = vec![CODEX_HOOK_TRUST_FLAG.to_owned()];
    let mut events = status_events.to_vec();
    if !events.contains(&GUARD_EVENT) {
        events.push(GUARD_EVENT);
    }
    for event in events {
        let commands = if event == GUARD_EVENT {
            vec![guard, &status]
        } else {
            vec![&status]
        };
        args.extend(codex_event_args(event, &commands));
    }
    args
}

/// Whether the project at `dir`, or a folder above it up to the one with
/// `.git`, has Codex hooks of its own: a `.codex/hooks.json`, or a root `hooks`
/// key in `.codex/config.toml`; a file that cannot be read or parsed counts.
/// [`CODEX_HOOK_TRUST_FLAG`] would run them with no trust prompt (spike M1 of
/// 2026-10-28), so the caller then gives neither (ADR-0085, 2026-10-29).
pub fn codex_project_has_hooks(dir: &Path) -> bool {
    let mut layers = Vec::new();
    for layer in dir.ancestors() {
        layers.push(layer);
        if layer.join(".git").exists() {
            return layers.into_iter().any(codex_layer_has_hooks);
        }
    }
    codex_layer_has_hooks(dir)
}

/// [`codex_project_has_hooks`] for one folder.
fn codex_layer_has_hooks(dir: &Path) -> bool {
    let codex = dir.join(".codex");
    if !matches!(codex.join("hooks.json").try_exists(), Ok(false)) {
        return true;
    }
    match std::fs::read_to_string(codex.join("config.toml")) {
        Ok(text) => text
            .parse::<toml::Table>()
            .map_or(true, |table| table.contains_key("hooks")),
        Err(e) => e.kind() != std::io::ErrorKind::NotFound,
    }
}

/// The hook command line Codex runs on this platform.
pub fn codex_hook_command(exe: &Path) -> String {
    codex_hook_command_for(exe, cfg!(windows))
}

/// The guard command line Codex runs on this platform.
pub fn codex_guard_command(exe: &Path) -> String {
    codex_command_line(exe, cfg!(windows), "hook guard --vendor codex")
}

/// The hook command line for a Windows or a Unix Codex. On Windows Codex runs
/// a hook through `pwsh -NoProfile -Command`, where a quoted path is a string
/// and not a call, so the command starts with the call operator `&`; the
/// path has `/`. On Unix it is a shell command line.
pub fn codex_hook_command_for(exe: &Path, windows: bool) -> String {
    codex_command_line(exe, windows, "hook status codex")
}

/// `exe` quoted for the Codex shell of the platform, then `words`.
fn codex_command_line(exe: &Path, windows: bool, words: &str) -> String {
    let exe = crate::exe::plain_path(exe.to_path_buf());
    let text = exe.to_string_lossy();
    if windows {
        let path = text
            .replace('\\', "/")
            .replace('`', "``")
            .replace('$', "`$")
            .replace('"', "`\"");
        format!("& \"{path}\" {words}")
    } else {
        format!("{} {words}", shell_quote(&text))
    }
}

/// The command `ralphy doctor` runs to check the Codex hook: the program and
/// its arguments, run without a shell, the same program and arguments a
/// Codex hook runs.
pub fn codex_check_hook(exe: &Path) -> HookCommand {
    HookCommand {
        program: crate::exe::plain_path(exe.to_path_buf()),
        args: ["hook", "status", "codex"].map(String::from).to_vec(),
        form: HookForm::Exec,
        reason: "the check runs the program and the arguments of the Codex hook without a shell"
            .to_owned(),
    }
}

/// `text` as a TOML basic string: in quotes, with `\` and `"` escaped. A
/// `\` left bare in a Windows path is an invalid TOML escape, and Codex then
/// rejects the whole `-c`.
fn toml_basic_string(text: &str) -> String {
    format!("\"{}\"", text.replace('\\', "\\\\").replace('"', "\\\""))
}
