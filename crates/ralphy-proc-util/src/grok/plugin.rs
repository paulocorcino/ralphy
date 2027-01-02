//! The plugin folders with Ralphy's hooks: the form Grok Build loads, and the
//! one folder of the consoles (ADR-0114 D7 and D13).

use std::path::{Path, PathBuf};

use anyhow::{Context, Result};
use serde_json::{json, Map, Value};

use crate::hook_form::HookCommand;
use crate::owned::write_if_changed;

/// The flag that loads the hooks of a folder, and nothing else of it.
pub const PLUGIN_DIR_FLAG: &str = "--plugin-dir";

/// The folder of the consoles inside the Ralphy folder. Grok Build keeps its
/// path in each session it creates, and a session whose folder is gone has no
/// hooks and no message (measured with 2.0.31). So every console has the same
/// folder, and nothing deletes it.
const CONSOLE_PLUGIN_DIR: &str = "grok-console-plugin";

/// The arguments of `ralphy` that the hooks of a console run.
const STATUS_ARGS: [&str; 3] = ["hook", "status", "grok"];

/// The guard of a console: it judges only the `git worktree` rule.
// ADR-0100 D15.
const GUARD_ARGS: [&str; 6] = ["hook", "guard", "--vendor", "grok", "--scope", "worktree"];

/// The shell tool, in Claude's name, which Grok Build maps to its own.
const GUARDED_TOOL: &str = "Bash";

/// The seconds Grok Build waits for the status hook. Past it the turn goes on.
const STATUS_TIMEOUT_SECS: u64 = 10;

/// The seconds for a failed turn: that hook also reads the plan, which took 10
/// seconds (measured with 2.0.31).
const FAILURE_TIMEOUT_SECS: u64 = 40;

/// The events of the status hook. The subagent events are left out: `Stop`
/// names the subagents that still run.
const STATUS_EVENTS: [&str; 10] = [
    "SessionStart",
    "UserPromptSubmit",
    "PreToolUse",
    "PostToolUse",
    "PostToolUseFailure",
    "PermissionDenied",
    "Notification",
    "Stop",
    "StopCancelled",
    "StopFailure",
];

/// Write the plugin `name` with `hooks` into the folder `dir`. The hooks are in
/// Claude's nested form: an entry in Cursor's flat form is never loaded, with
/// no message (measured with 2.0.31).
pub fn write_plugin(dir: &Path, name: &str, hooks: &Value) -> Result<()> {
    let manifest = json!({ "name": name, "version": "1.0.0" });
    for (folder, file, content) in [
        (".claude-plugin", "plugin.json", &manifest),
        ("hooks", "hooks.json", &json!({ "hooks": hooks })),
    ] {
        let folder = dir.join(folder);
        std::fs::create_dir_all(&folder)
            .with_context(|| format!("creating {}", folder.display()))?;
        write_if_changed(&folder.join(file), &content.to_string())?;
    }
    Ok(())
}

/// One hook that runs `exe` with `args`, with no shell.
pub fn hook_entry(exe: &Path, args: &[&str], timeout: u64) -> Result<Map<String, Value>> {
    let exe = exe
        .to_str()
        .with_context(|| format!("the program path {} is not Unicode", exe.display()))?;
    let mut entry = Map::new();
    entry.insert("type".into(), "command".into());
    entry.insert("command".into(), exe.into());
    entry.insert("args".into(), args.into());
    entry.insert("timeout".into(), timeout.into());
    Ok(entry)
}

/// The plugin folder of every console, as an absolute path.
pub fn console_plugin_dir() -> Result<PathBuf> {
    crate::owned::folder(
        std::env::var_os("RALPHY_DAEMON_DIR"),
        crate::home_dir(),
        CONSOLE_PLUGIN_DIR,
    )
}

/// Make the plugin folder `dir` ready for a console: its status hooks and the
/// worktree guard run `exe`. They do not fail closed, so a broken hook never
/// stops the agent.
pub fn prepare_console_plugin(dir: &Path, exe: &Path) -> Result<()> {
    let exe = crate::exe::plain_path(exe.to_path_buf());
    let mut hooks = Map::new();
    for event in STATUS_EVENTS {
        let timeout = if event == "StopFailure" {
            FAILURE_TIMEOUT_SECS
        } else {
            STATUS_TIMEOUT_SECS
        };
        let entry = hook_entry(&exe, &STATUS_ARGS, timeout)?;
        hooks.insert(event.into(), json!([{ "hooks": [entry] }]));
    }
    let status = hook_entry(&exe, &STATUS_ARGS, STATUS_TIMEOUT_SECS)?;
    let guard = hook_entry(&exe, &GUARD_ARGS, STATUS_TIMEOUT_SECS)?;
    hooks.insert(
        "PreToolUse".into(),
        json!([{ "hooks": [status] }, { "matcher": GUARDED_TOOL, "hooks": [guard] }]),
    );
    write_plugin(dir, "ralphy-agent-state", &Value::Object(hooks))
}

/// The command `ralphy doctor` runs to check the hook of a console.
pub fn console_check_hook(exe: &Path) -> HookCommand {
    crate::hook_form::without_shell(exe, &STATUS_ARGS)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_console_plugin_runs_the_status_hook_and_the_worktree_guard() {
        let dir = tempfile::tempdir().expect("a temp dir");
        let plugin = dir.path().join("plugin");
        prepare_console_plugin(&plugin, Path::new("/it's here/ralphy")).expect("the plugin");
        assert!(plugin.join(".claude-plugin/plugin.json").is_file());
        let text = std::fs::read_to_string(plugin.join("hooks/hooks.json")).expect("the hooks");
        let file: Value = serde_json::from_str(&text).expect("JSON");
        let hooks = file["hooks"].as_object().expect("events");
        assert_eq!(hooks.len(), STATUS_EVENTS.len());
        let entry = |args: &[&str]| {
            json!({
                "type": "command",
                "command": "/it's here/ralphy",
                "args": args,
                "timeout": 10,
            })
        };
        let guard = ["hook", "guard", "--vendor", "grok", "--scope", "worktree"];
        let tool = json!([
            { "hooks": [entry(&["hook", "status", "grok"])] },
            { "matcher": "Bash", "hooks": [entry(&guard)] },
        ]);
        assert_eq!(hooks["PreToolUse"], tool);
        assert_eq!(hooks["StopFailure"][0]["hooks"][0]["timeout"], 40);
    }
}
