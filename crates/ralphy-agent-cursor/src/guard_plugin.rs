//! The plugin folder that gives `cursor-agent` Ralphy's guard (ADR-0100 D4a).
//! It is in the scratch config folder of the run and reaches the vendor with
//! `--plugin-dir`, so nothing is written in the project or in `~/.cursor`.

use std::path::{Path, PathBuf};

use anyhow::{Context, Result};
use serde_json::json;

/// The guard's folder in the scratch config folder `config_dir`.
pub(crate) fn dir(config_dir: &Path) -> PathBuf {
    config_dir.join("ralphy-guard")
}

/// Write the plugin whose hook runs the guard of `exe` before each shell
/// command. `failClosed`: a hook that cannot run blocks the command (measured
/// with 2026.12.29; without it, the command runs).
pub(crate) fn write(config_dir: &Path, exe: &Path) -> Result<()> {
    let hook = json!({ "command": hook_command(exe, cfg!(windows))?, "failClosed": true });
    let files = [
        (
            ".cursor-plugin/plugin.json",
            json!({ "name": "ralphy-guard", "version": "1.0.0" }),
        ),
        (
            "hooks/hooks.json",
            json!({ "version": 1, "hooks": { "beforeShellExecution": [hook] } }),
        ),
    ];
    for (name, content) in files {
        let path = dir(config_dir).join(name);
        if let Some(parent) = path.parent() {
            std::fs::create_dir_all(parent)
                .with_context(|| format!("creating {}", parent.display()))?;
        }
        std::fs::write(&path, content.to_string())
            .with_context(|| format!("writing {}", path.display()))?;
    }
    Ok(())
}

/// The command line of the hook, for PowerShell on Windows and `sh` elsewhere.
fn hook_command(exe: &Path, windows: bool) -> Result<String> {
    let exe = exe
        .to_str()
        .with_context(|| format!("the program path {} is not Unicode", exe.display()))?;
    let quote = if windows { "''" } else { r"'\''" };
    let exe = exe.replace('\'', quote);
    Ok(format!("'{exe}' hook guard --vendor cursor"))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_hook_runs_the_guard_before_each_shell_command_and_fails_closed() {
        let config = tempfile::tempdir().expect("a temp dir");
        write(config.path(), Path::new("/opt/ralphy")).expect("the plugin");
        let plugin = dir(config.path());
        assert!(plugin.join(".cursor-plugin/plugin.json").is_file());
        let text = std::fs::read_to_string(plugin.join("hooks/hooks.json")).expect("the hooks");
        let hooks: serde_json::Value = serde_json::from_str(&text).expect("JSON");
        assert_eq!(
            hooks["hooks"]["beforeShellExecution"],
            json!([{
                "command": "'/opt/ralphy' hook guard --vendor cursor",
                "failClosed": true,
            }])
        );
    }

    #[test]
    fn a_quote_in_the_program_path_is_escaped_for_its_shell() {
        let exe = Path::new("/it's/ralphy");
        let windows = hook_command(exe, true).expect("a command");
        assert_eq!(windows, "'/it''s/ralphy' hook guard --vendor cursor");
        let unix = hook_command(exe, false).expect("a command");
        assert_eq!(unix, r"'/it'\''s/ralphy' hook guard --vendor cursor");
    }
}
