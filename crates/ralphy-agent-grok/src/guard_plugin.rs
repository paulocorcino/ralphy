//! The plugin folder with Ralphy's hooks: the guard before each command and
//! each file write, and the proof that the hooks run (ADR-0114 D7 and D8).
//! It is in the folder of the run and reaches the vendor with `--plugin-dir`,
//! so nothing is written in the project.

use std::path::{Path, PathBuf};

use anyhow::{Context, Result};
use serde_json::{json, Value};

/// The plugin's name, which the vendor prints when a hook blocks a prompt.
const NAME: &str = "ralphy-guard";

/// The tools the guard judges, in Claude's names, which Grok Build maps to
/// `run_terminal_command`, `search_replace` and `write`.
const GUARDED_TOOLS: &str = "Bash|Edit|Write";

/// The seconds one hook may take. Past it, `failClosed` blocks the call.
const HOOK_TIMEOUT_SECS: u64 = 30;

/// Write the plugin whose hooks run `exe` into `dir`, and give its folder.
pub(crate) fn write(dir: &Path, exe: &Path) -> Result<PathBuf> {
    let plugin = dir.join(NAME);
    let manifest = json!({ "name": NAME, "version": "1.0.0" });
    for (file, content) in [
        (".claude-plugin/plugin.json", manifest),
        ("hooks/hooks.json", hooks(exe)?),
    ] {
        let path = plugin.join(file);
        if let Some(parent) = path.parent() {
            std::fs::create_dir_all(parent)
                .with_context(|| format!("creating {}", parent.display()))?;
        }
        std::fs::write(&path, content.to_string())
            .with_context(|| format!("writing {}", path.display()))?;
    }
    Ok(plugin)
}

/// The hooks file, in Claude's nested form: an entry in Cursor's flat form is
/// never loaded, with no message (measured with 2.0.31).
fn hooks(exe: &Path) -> Result<Value> {
    let exe = exe
        .to_str()
        .with_context(|| format!("the program path {} is not Unicode", exe.display()))?;
    let entry = |args: &[&str]| {
        json!({
            "type": "command",
            "command": exe,
            "args": args,
            "failClosed": true,
            "timeout": HOOK_TIMEOUT_SECS,
        })
    };
    Ok(json!({ "hooks": {
        "UserPromptSubmit": [{ "hooks": [entry(&["hook", "proof"])] }],
        "PreToolUse": [{
            "matcher": GUARDED_TOOLS,
            "hooks": [entry(&["hook", "guard", "--vendor", "grok"])],
        }],
    }}))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_plugin_guards_each_tool_call_and_fails_closed() {
        let dir = tempfile::tempdir().expect("a temp dir");
        let plugin = write(dir.path(), Path::new("/it's here/ralphy")).expect("the plugin");
        assert!(plugin.join(".claude-plugin/plugin.json").is_file());
        let text = std::fs::read_to_string(plugin.join("hooks/hooks.json")).expect("the hooks");
        let file: Value = serde_json::from_str(&text).expect("JSON");
        let guard = &file["hooks"]["PreToolUse"][0];
        assert_eq!(guard["matcher"], "Bash|Edit|Write");
        assert_eq!(
            guard["hooks"][0],
            json!({
                "type": "command",
                "command": "/it's here/ralphy",
                "args": ["hook", "guard", "--vendor", "grok"],
                "failClosed": true,
                "timeout": 30,
            })
        );
        let proof = &file["hooks"]["UserPromptSubmit"][0]["hooks"][0];
        assert_eq!(proof["args"], json!(["hook", "proof"]));
        assert_eq!(proof["failClosed"], true);
    }
}
