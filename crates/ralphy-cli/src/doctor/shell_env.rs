//! The shell-environment line of `doctor`: what the running daemon reports at
//! `GET /api/shell-env`. It shows names, never values.

use serde::Deserialize;

use super::{Tool, ToolLine};

/// The most names the line lists; the rest are counted.
const NAMES_SHOWN: usize = 12;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Deserialize)]
#[serde(rename_all = "snake_case")]
pub(crate) enum ReplyState {
    Resolved,
    Failed,
    Pending,
    NotUsed,
}

/// The reply of the daemon.
#[derive(Debug, Clone, PartialEq, Eq, Deserialize)]
pub(crate) struct ShellEnvReply {
    pub state: ReplyState,
    pub reason: Option<String>,
    pub names: Vec<String>,
}

fn names_text(names: &[String]) -> String {
    let shown = names.iter().take(NAMES_SHOWN).cloned().collect::<Vec<_>>();
    match names.len().saturating_sub(NAMES_SHOWN) {
        0 => shown.join(", "),
        more => format!("{} and {more} more", shown.join(", ")),
    }
}

fn text_of(reply: &ShellEnvReply) -> (bool, String) {
    match reply.state {
        ReplyState::Resolved => (
            true,
            format!(
                "the daemon read your shell environment and adds {} variable(s): {}",
                reply.names.len(),
                names_text(&reply.names)
            ),
        ),
        ReplyState::Failed => {
            let reason = reply.reason.as_deref().unwrap_or("no reason given");
            (
                false,
                format!(
                    "the daemon could not read your shell environment ({reason}); \
                     consoles get the last good one, or the daemon's own"
                ),
            )
        }
        ReplyState::Pending => (
            true,
            "the daemon is still reading your shell environment".to_owned(),
        ),
        ReplyState::NotUsed => (true, String::new()),
    }
}

/// The line for `reply`; none when the daemon does not use the shell environment.
pub(super) fn shell_env_line(reply: &ShellEnvReply) -> Option<ToolLine> {
    if reply.state == ReplyState::NotUsed {
        return None;
    }
    let (ok, text) = text_of(reply);
    Some(ToolLine {
        tool: Tool::ShellEnv,
        name: "shell environment".to_owned(),
        ok,
        required: false,
        version: None,
        text,
        fix: None,
    })
}
