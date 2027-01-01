//! Building a headless Grok Build call: the command line and the environment
//! that keeps the operator's own setup out of it (ADR-0114 D4, D5 and D6).

use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};

use ralphy_proc_util::grok::{operator_auth_file, AUTH_PATH_ENV, HOME_ENV, NO_LEADER};

/// The variables that turn a data flow or a feature off in a run.
const OFF_IN_A_RUN: [(&str, &str); 7] = [
    ("GROK_DISABLE_AUTOUPDATER", "1"),
    ("GROK_MEMORY", "0"),
    ("GROK_CLOUD_AGENTS", "0"),
    ("GROK_WORKFLOWS", "0"),
    ("GROK_TELEMETRY_TRACE_UPLOAD", "0"),
    ("DISABLE_TELEMETRY", "1"),
    ("DISABLE_ERROR_REPORTING", "1"),
];

/// The products whose setup Grok Build reads, and the parts it reads.
const FOREIGN_PRODUCTS: [&str; 2] = ["CLAUDE", "CURSOR"];
const FOREIGN_PARTS: [&str; 5] = ["HOOKS", "SKILLS", "MCPS", "RULES", "AGENTS"];

/// A git-bash terminal sets these, and Grok Build then runs its commands in
/// git-bash. Without them it uses `PowerShell` (measured with 2.0.31).
const GIT_BASH_VARS: [&str; 3] = ["SHELL", "MSYSTEM", "EXEPATH"];

/// The second layer under the guard (ADR-0114 D7).
const DENY_PUSH: &str = "Bash(git push*)";

/// The session a call works in.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Session<'a> {
    /// A new one, with this id.
    New(&'a str),
    /// The one with this id, which exists.
    Resume(&'a str),
}

/// What the calls of one session share.
#[derive(Debug, Clone, Copy)]
pub(crate) struct Launch<'a> {
    pub(crate) install: &'a Install,
    /// The plugin folder with the guard.
    pub(crate) plugin: &'a Path,
    pub(crate) work_dir: &'a Path,
    pub(crate) model: Option<&'a str>,
    pub(crate) effort: Option<&'a str>,
}

/// The program and the home of every call of Ralphy.
#[derive(Debug, Clone)]
pub(crate) struct Install {
    /// The program, or the name a failed start shows when it is missing.
    pub(crate) program: PathBuf,
    /// The home Ralphy owns.
    pub(crate) home: PathBuf,
}

impl Install {
    pub(crate) fn of_this_computer() -> anyhow::Result<Self> {
        Ok(Self {
            program: ralphy_proc_util::grok::locate_grok().unwrap_or_else(|| "grok".into()),
            home: ralphy_proc_util::grok::owned_home()?,
        })
    }
}

/// A call in the owned home, with piped streams: what a run, a check and a
/// read-out have in common.
pub(crate) fn isolated(install: &Install, cwd: &Path) -> Command {
    let mut cmd = Command::new(&install.program);
    cmd.current_dir(cwd)
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .env(HOME_ENV, &install.home)
        .envs(OFF_IN_A_RUN);
    for product in FOREIGN_PRODUCTS {
        for part in FOREIGN_PARTS {
            cmd.env(format!("GROK_{product}_{part}_ENABLED"), "0");
        }
    }
    if let Some(auth) = operator_auth_file() {
        cmd.env(AUTH_PATH_ENV, auth);
    }
    if cfg!(windows) {
        for name in GIT_BASH_VARS {
            cmd.env_remove(name);
        }
    }
    cmd
}

/// The headless call of `launch` in `session`. The prompt goes on stdin:
/// the longest charter does not fit a Windows command line.
///
/// Not passed on purpose: `--trust` (the repo's own hooks stay off), `--worktree`
/// (Ralphy owns its branches), `--cloud`, and `--sandbox`, which enforces nothing
/// on Windows and turns always-approve off.
pub(crate) fn headless(launch: Launch<'_>, session: Session<'_>) -> Command {
    let mut cmd = isolated(launch.install, launch.work_dir);
    cmd.args(["-p", "--output-format", "stream-json", "--always-approve"])
        .arg(NO_LEADER)
        .args(["--deny", DENY_PUSH])
        .arg("--plugin-dir")
        .arg(launch.plugin);
    for (flag, value) in [("--model", launch.model), ("--effort", launch.effort)] {
        if let Some(value) = value {
            cmd.args([flag, value]);
        }
    }
    match session {
        Session::New(id) => cmd.args(["--session-id", id]),
        Session::Resume(id) => cmd.args(["--resume", id]),
    };
    cmd
}

/// The effort word Grok Build takes for a word of Ralphy: its highest level is
/// `xhigh` (measured with 2.0.31: "use one of: low, medium, high, xhigh").
pub(crate) fn effort_level(word: &str) -> &str {
    match word {
        "max" => "xhigh",
        other => other,
    }
}

#[cfg(test)]
mod tests;
