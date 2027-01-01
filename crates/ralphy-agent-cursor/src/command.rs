//! Building the headless `cursor-agent` invocation: resolving a binary that is on
//! `PATH` on neither platform (ADR-0042 D14), seeding the scratch configuration
//! directory that keeps a run out of the operator's own Cursor state (D17), and
//! fixing the argv that refuses this vendor's default blast radius (D4/D7/D18).

use std::ffi::OsString;
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};

use anyhow::{Context, Result};

use crate::guard_plugin;

/// Mint the session id Ralphy hands the CLI with `--resume`. A v4 UUID: `--resume`
/// with an id that has never existed is accepted silently and echoed back as
/// `system/init.session_id`, so `create-chat` costs a process spawn for nothing
/// (ADR-0042 D10). Adoption is VERIFIED against this value, never assumed.
pub(crate) fn mint_session_id() -> String {
    uuid::Uuid::new_v4().to_string()
}

/// The model value Ralphy sends when it has no preference. **Never omission**: on
/// this vendor an absent `--model` does not mean "the account default", it means
/// "whatever the last invocation left in `cli-config.json`" (ADR-0042 D4).
pub(crate) const AUTO_MODEL: &str = "auto";

/// The vendor's own name for the two shims it installs for one binary (D14).
const NAMES: [&str; 2] = ["cursor-agent", "agent"];

/// Locate the Cursor CLI against the real environment. `None` means the vendor is
/// not installed — `ralphy init`'s gate reports presence through this, never
/// through `locate_program("cursor")`, which would look for the wrong binary name.
///
/// The search itself lives in `ralphy-proc-util` (ADR-0042 D19): the daemon's
/// interactive launch needs the same resolution and may not import the core, which
/// this crate does.
pub fn locate_cursor() -> Option<PathBuf> {
    ralphy_proc_util::cursor::locate_cursor()
}

/// What a `Command` is constructed with. Falls back to the bare name so the spawn
/// failure names the vendor rather than an empty path.
pub(crate) fn resolve_cursor_program() -> OsString {
    locate_cursor().map_or_else(|| NAMES[0].into(), PathBuf::into_os_string)
}

/// The single configuration file that carries the operator's policy (D17). Their
/// `permissions.deny` list lives here, and D7 says that policy is deliberate — so
/// it flows IN to the scratch directory. Nothing flows back.
const CLI_CONFIG: &str = "cli-config.json";

/// Where the operator's own Cursor configuration lives: their explicit
/// `CURSOR_CONFIG_DIR` if they set one (an operator already isolating Cursor is
/// still entitled to their own policy), else `$XDG_CONFIG_HOME/cursor`, else
/// `~/.cursor`.
pub(crate) fn operator_config_dir() -> Option<PathBuf> {
    if let Some(dir) = std::env::var_os("CURSOR_CONFIG_DIR") {
        return Some(PathBuf::from(dir));
    }
    if let Some(xdg) = std::env::var_os("XDG_CONFIG_HOME") {
        return Some(PathBuf::from(xdg).join("cursor"));
    }
    ralphy_adapter_support::home_dir().map(|h| h.join(".cursor"))
}

/// D17: seed the run's scratch configuration directory from the operator's own.
///
/// `--model` — successful or rejected — rewrites `cli-config.json`'s `model`,
/// `selectedModel` and `modelSelectionHistory` keys, so an unisolated run would
/// reassign the default model of the operator's interactive Cursor sessions. The
/// scratch directory contains that: policy flows in, mutations die with the run.
///
/// **Copies one file, one way.** A missing operator directory or a missing
/// `cli-config.json` is not an error — a fresh install has neither, and the run
/// proceeds against vendor defaults.
pub(crate) fn seed_cursor_config_dir(operator_dir: Option<&Path>, scratch: &Path) -> Result<()> {
    std::fs::create_dir_all(scratch)
        .with_context(|| format!("creating the scratch config dir {}", scratch.display()))?;
    let Some(src) = operator_dir.map(|d| d.join(CLI_CONFIG)) else {
        return Ok(());
    };
    if !src.is_file() {
        return Ok(());
    }
    std::fs::copy(&src, scratch.join(CLI_CONFIG))
        .with_context(|| format!("seeding {} from {}", scratch.display(), src.display()))?;
    Ok(())
}

/// Build the headless `cursor-agent` command both `plan` and `execute` go through.
///
/// The charter is NEVER on argv: `prompt.plan.staged.md` is 25 917 bytes before any
/// issue body against a Windows argv ceiling of ~32 KB, and the spike verified a
/// 26 372-byte payload arriving whole on stdin with markers intact on its first and
/// last line (D2). `-p` here is the vendor's *print mode* switch, which takes no
/// value — there is no prompt word in the argv at all.
///
/// `--model` is ALWAYS present, `auto` when Ralphy has no preference (D4 — see
/// [`AUTO_MODEL`]; omitting it is never correct on this vendor).
/// `--force` is required for non-interactive operation, and the operator's own
/// `permissions.deny` still wins over it (D7).
/// `--output-format stream-json` selects the record stream the fold reads.
/// `--resume` carries Ralphy's minted id, so the session is addressable before the
/// child is spawned (D10).
///
/// The refused flags are refused by ABSENCE, and each is a capability: `--auto-review`
/// (a server-side classifier that prompts — fatal headless — and ships tool-call
/// decisions to a Cursor service), `--approve-mcps` (`.cursor/mcp.json` is
/// repo-local, so a cloned repository could propose servers), `-w`/`--worktree`/
/// `--worktree-base` (Ralphy owns its branches, and `.cursor/worktrees.json`
/// executes repo-local setup scripts), `--mode plan`/`--plan` (hard read-only and
/// it overrides the charter, D9). `--sandbox` is deliberately left unset: forcing a
/// sandbox mode is a capability decision this spike gathered no evidence for.
///
/// The environment is set with care. `CURSOR_CONFIG_DIR` is the D17 containment.
/// `CURSOR_AGENT_DISABLE_DEBUG_LOG` turns off a debug log the CLI writes for every
/// invocation, unasked, into the OS temp directory (D18) — a queue run produces
/// hundreds of invocations and the files name the operator's repositories.
/// On **Windows only**, the shell variables are set by [`set_shell`] (D20).
/// `--plugin-dir` carries Ralphy's guard ([`guard_plugin`], ADR-0100 D4a).
/// `CURSOR_API_KEY`/`CURSOR_AUTH_TOKEN` are left untouched: Ralphy sets neither,
/// and scrubbing them would break an operator who authenticates that way (D8).
pub(crate) fn build_cursor_command(
    session_id: &str,
    model: Option<&str>,
    work_dir: &Path,
    config_dir: &Path,
) -> Command {
    let mut cmd = Command::new(resolve_cursor_program());
    cmd.current_dir(work_dir)
        .arg("-p")
        .arg("--model")
        .arg(model.unwrap_or(AUTO_MODEL))
        .arg("--force")
        .arg("--output-format")
        .arg("stream-json")
        .arg("--resume")
        .arg(session_id)
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .env("CURSOR_CONFIG_DIR", config_dir)
        .env("CURSOR_AGENT_DISABLE_DEBUG_LOG", "1");
    if set_shell(&mut cmd) {
        cmd.arg("--plugin-dir").arg(guard_plugin::dir(config_dir));
    }
    cmd
}

/// Set the shell variables of `cmd`, and say whether the vendor's hooks run in
/// that shell. Where they do not, a guard would refuse every command.
#[cfg(windows)]
fn set_shell(cmd: &mut Command) -> bool {
    let shell = ShellEnv::of_this_host();
    let hooks_run = shell == ShellEnv::PowerShell;
    shell.apply(cmd);
    hooks_run
}

#[cfg(not(windows))]
fn set_shell(_cmd: &mut Command) -> bool {
    true
}

/// The variables that make `cursor-agent` choose git-bash. A git-bash terminal
/// sets all three, so they do not show a choice of the operator.
#[cfg(windows)]
const GIT_BASH_VARS: [&str; 3] = ["SHELL", "MSYSTEM", "EXEPATH"];

/// The shell variables `cursor-agent` gets on Windows (ADR-0042 D20).
#[cfg(windows)]
#[derive(Debug, PartialEq, Eq)]
enum ShellEnv {
    /// Without [`GIT_BASH_VARS`] the vendor picks PowerShell, the only shell in
    /// which its hooks run: it writes each hook command in PowerShell syntax
    /// and, in bash, refuses every tool call (measured with 2026.12.29).
    PowerShell,
    /// A computer with no PowerShell.
    GitBash(PathBuf),
    /// No PowerShell, and the operator set `SHELL` or there is no git-bash.
    Inherited,
}

#[cfg(windows)]
impl ShellEnv {
    fn of_this_host() -> Self {
        let on_path = |name| {
            let (path, pathext) = (std::env::var_os("PATH"), std::env::var_os("PATHEXT"));
            ralphy_proc_util::find_program(name, path, pathext).is_some()
        };
        Self::choose(
            on_path("pwsh") || on_path("powershell"),
            std::env::var_os("SHELL").as_deref(),
            ralphy_proc_util::locate_git_bash(),
        )
    }

    fn choose(
        has_powershell: bool,
        existing_shell: Option<&std::ffi::OsStr>,
        git_bash: Option<PathBuf>,
    ) -> Self {
        match (has_powershell, existing_shell, git_bash) {
            (true, _, _) => Self::PowerShell,
            (false, None, Some(bash)) => Self::GitBash(bash),
            (false, _, _) => Self::Inherited,
        }
    }

    fn apply(self, cmd: &mut Command) {
        match self {
            Self::PowerShell => {
                for name in GIT_BASH_VARS {
                    cmd.env_remove(name);
                }
            }
            // Without `MSYSTEM` the vendor cannot read an exit code from git-bash.
            Self::GitBash(bash) => {
                cmd.env("SHELL", bash).env("MSYSTEM", "MINGW64");
            }
            Self::Inherited => {}
        }
    }
}

/// The one-shot builder (`init` / `triage` / `consolidate` / `diagnose`).
///
/// Identical argv and environment hygiene to [`build_cursor_command`] — the same
/// D4/D7/D17/D18 stance applies to a one-shot, which walks the same repository the
/// run path does. The only difference is the session id: a one-shot is never
/// resumed and nothing looks it up afterwards, so it gets a fresh minted id rather
/// than one the caller has to thread through.
pub(crate) fn build_cursor_init_command(
    model: Option<&str>,
    cwd: &Path,
    config_dir: &Path,
) -> Command {
    build_cursor_command(&mint_session_id(), model, cwd, config_dir)
}

#[cfg(test)]
mod tests;
