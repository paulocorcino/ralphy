//! The secrets no child of the daemon gets. The boot path removes them from
//! the daemon's own environment once, before the runtime and its threads
//! exist ([`take_boot_secrets`]), so a child that a library crate starts gets
//! none of them. Every spawn site in this crate still removes them from its
//! child at the spawn.
// ADR-0072 D7: a secret Ralphy owns is removed from the environment of every child.

use std::ffi::{OsStr, OsString};

/// The name of the events sink token. The CLI owns it
/// (`ralphy_cli::events::config::TOKEN_ENV`); a test there checks the two agree.
pub const EVENTS_TOKEN_ENV: &str = "RALPHY_EVENTS_TOKEN";

/// The environment variables that hold a secret of the daemon: its access
/// token, the Telegram bot token and the events sink token.
pub const SECRET_ENV: [&str; 3] = [
    crate::auth::TOKEN_ENV,
    ralphy_telegram::config::TOKEN_ENV,
    EVENTS_TOKEN_ENV,
];

/// Remove every [`SECRET_ENV`] variable from the environment `cmd` gives its
/// child. Call it on each `Command` before `spawn` or `output`.
pub fn remove_secrets(cmd: &mut std::process::Command) {
    for key in SECRET_ENV {
        cmd.env_remove(key);
    }
}

/// Read the access token and the Telegram token of the environment, then
/// remove every [`SECRET_ENV`] variable from the daemon's own environment.
/// Returns the non-empty access token. Call it once, before any thread of the
/// daemon exists: a write to the environment races every other thread.
#[expect(
    clippy::disallowed_methods,
    reason = "it removes the secrets from the daemon's own environment once, on the boot path, \
              before the runtime starts a thread, for every child started after it"
)]
pub fn take_boot_secrets() -> Option<String> {
    let token = crate::auth::env_token();
    crate::telegram_state::capture_env_token();
    for key in SECRET_ENV {
        std::env::remove_var(key);
    }
    token
}

/// The kind of child, which decides the names it loses and the values it gets.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ChildKind {
    /// A console or an agent session in a PTY.
    Terminal,
    /// A `ralphy` child of a run or a verb, on pipes.
    Pipe,
}

/// The environment a child gets on top of the daemon's own: the names to
/// remove, then the values to set, in order (a later set wins).
#[derive(Debug, Default, PartialEq, Eq)]
pub struct ChildEnv {
    pub removals: Vec<OsString>,
    pub sets: Vec<(OsString, OsString)>,
}

/// Variables that suppress colour. They speak for the pipes of the shell that
/// started the daemon, and a PTY child is a terminal: `NO_COLOR=1` from an
/// agent's shell tool would give every console a monochrome agent.
/// `FORCE_COLOR=0` is the same suppression.
pub const COLOUR_SUPPRESSORS: [&str; 2] = ["NO_COLOR", "FORCE_COLOR"];

/// The markers a running Claude Code session sets on its children (measured
/// against Claude Code 2.1.280). A console is a session of its own, never a
/// child of whatever started the daemon: `CLAUDE_CODE_CHILD_SESSION` turns
/// transcript saving off, and the messaging pair points at the parent's socket.
/// Operator configuration (`CLAUDE_CODE_USE_*`, ...) is not a marker.
pub const INHERITED_SESSION_MARKERS: [&str; 11] = [
    "CLAUDECODE",
    "CLAUDE_CODE_CHILD_SESSION",
    "CLAUDE_CODE_SESSION_ID",
    "CLAUDE_CODE_SESSION_ATTENDED",
    "CLAUDE_CODE_ENTRYPOINT",
    "CLAUDE_CODE_EXECPATH",
    "CLAUDE_CODE_MESSAGING_SOCKET",
    "CLAUDE_CODE_MESSAGING_TOKEN",
    "CLAUDE_AGENT_SDK_VERSION",
    "CLAUDE_PID",
    "AI_AGENT",
];

/// What the daemon declares itself to be to every PTY child: the consumer is
/// xterm.js with truecolor, so a child never guesses from an inherited `TERM`.
pub const TERMINAL_ENV: [(&str, &str); 2] =
    [("TERM", "xterm-256color"), ("COLORTERM", "truecolor")];

/// The shell environment the daemon resolves sets this on the shell it runs.
pub const RESOLVING_SHELL_ENV: &str = "RALPHY_RESOLVING_SHELL_ENV";

/// Names that belong to one shell and are never copied from the shell environment.
const SHELL_ONLY_NAMES: [&str; 5] = ["PWD", "OLDPWD", "SHLVL", "_", RESOLVING_SHELL_ENV];

/// Whether `name` belongs to one shell, so no child gets it from the shell environment.
pub(crate) fn is_shell_only(name: &OsStr) -> bool {
    SHELL_ONLY_NAMES
        .iter()
        .any(|n| same_name(OsStr::new(n), name))
}

/// The environment of a child of `kind`: the daemon's own, the `shell`
/// environment over it, the removals, the terminal values, then `extra` (the
/// vendor's `spec.env`) last.
// ADR-0032 amendment of 2026-12-06, decision 6. `ralphy-pty` applies every
// removal before every set, so a removed name is filtered out of `shell` here.
pub fn compose(
    kind: ChildKind,
    shell: &[(OsString, OsString)],
    extra: &[(OsString, OsString)],
) -> ChildEnv {
    let removals: Vec<OsString> = removed_names(kind)
        .into_iter()
        .map(OsString::from)
        .collect();
    let dropped = |key: &OsString| removals.iter().any(|r| same_name(r, key)) || is_shell_only(key);
    let mut sets: Vec<(OsString, OsString)> =
        shell.iter().filter(|(k, _)| !dropped(k)).cloned().collect();
    if kind == ChildKind::Terminal {
        sets.extend(
            TERMINAL_ENV
                .iter()
                .map(|(k, v)| (OsString::from(k), OsString::from(v))),
        );
    }
    sets.extend(extra.iter().cloned());
    ChildEnv { removals, sets }
}

fn removed_names(kind: ChildKind) -> Vec<&'static str> {
    let mut names = Vec::new();
    if kind == ChildKind::Terminal {
        names.extend(COLOUR_SUPPRESSORS);
        names.extend(INHERITED_SESSION_MARKERS);
    }
    names.extend(SECRET_ENV);
    names
}

/// Environment names compare without case on Windows and with case elsewhere.
fn same_name(a: &OsStr, b: &OsStr) -> bool {
    if cfg!(windows) {
        a.eq_ignore_ascii_case(b)
    } else {
        a == b
    }
}

#[cfg(test)]
mod tests;
