//! What the operator left in a console and what its agent has scheduled:
//! facts that end or lose something when the process ends (ADR-0083
//! amendment 2026-12-23 (2)).

use std::sync::PoisonError;
use std::time::SystemTime;

use super::SessionManager;
use crate::session::SessionId;

/// How a console was used, as the idle-time trigger reads it.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) struct ConsoleUse {
    /// How many turns ended, whatever ended them.
    pub(crate) turns: u64,
    pub(crate) last_turn_end: Option<SystemTime>,
    /// The time of the operator's last input.
    pub(crate) last_input: Option<SystemTime>,
    pub(crate) unsent_text: bool,
}

impl SessionManager {
    pub(crate) fn console_use(&self, id: SessionId) -> Option<ConsoleUse> {
        let sessions = self.sessions.lock().unwrap_or_else(PoisonError::into_inner);
        let status = sessions
            .get(&id)?
            .agent_status
            .lock()
            .unwrap_or_else(PoisonError::into_inner);
        Some(status.console_use())
    }
}

/// What the input of one write leaves in the prompt; `None` when it changes
/// nothing there. Text leaves unsent text; an Enter at the end sends it, and
/// Ctrl+C clears it.
/// Alt+Enter (`ESC CR`) is a new line in the prompt, not an Enter.
pub(super) fn leaves_unsent(input: &[u8]) -> Option<bool> {
    let typed = without_sequences(input);
    let sent = typed.last() == Some(&b'\r') && input.last() == Some(&b'\r');
    if sent || input == b"\x03" {
        return Some(false);
    }
    typed
        .iter()
        .any(|b| *b >= 0x20 && *b != 0x7f)
        .then_some(true)
}

/// `input` without its escape sequences: keys such as arrows, the mouse, the
/// marks of a paste, and the replies of the terminal.
fn without_sequences(input: &[u8]) -> Vec<u8> {
    let mut typed = Vec::new();
    let mut rest = input;
    while let Some((&first, after)) = rest.split_first() {
        if first == 0x1b {
            rest = after_sequence(after);
        } else {
            typed.push(first);
            rest = after;
        }
    }
    typed
}

/// What follows the escape sequence whose bytes after `ESC` start `rest`.
fn after_sequence(rest: &[u8]) -> &[u8] {
    let end = match rest {
        // The old mouse report: three bytes after `M`.
        [b'[', b'M', ..] => 5,
        [b'[', params @ ..] => 2 + position(params, |b| (0x40..=0x7e).contains(&b)),
        // A string sequence ends with BEL or `ESC \`.
        [b']' | b'P', text @ ..] => match position(text, |b| b == 0x07 || b == 0x1b) {
            at if text.get(at) == Some(&0x1b) => at + 3,
            at => at + 2,
        },
        [b'O', ..] => 2,
        _ => 1,
    };
    rest.get(end..).unwrap_or_default()
}

fn position(bytes: &[u8], ends: impl Fn(u8) -> bool) -> usize {
    bytes.iter().position(|b| ends(*b)).unwrap_or(bytes.len())
}

/// Whether the agent has a scheduled task, after the last turn end in `lines`
/// that says it; `None` when no line does.
pub(super) fn scheduled_in(lines: &[String]) -> Option<bool> {
    let count = |line: &String| {
        let line: serde_json::Value = serde_json::from_str(line.trim()).ok()?;
        line.get("scheduled")?.as_u64()
    };
    lines.iter().filter_map(count).next_back().map(|n| n > 0)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn typed_or_pasted_text_stays_unsent_until_enter() {
        let rows: [(&[u8], Option<bool>); 13] = [
            (b"h", Some(true)),
            ("é".as_bytes(), Some(true)),
            (b"\x1b[200~two\rlines\x1b[201~", Some(true)),
            (b"\r", Some(false)),
            (b"hello\r", Some(false)),
            (b"\x1b\r", None),
            (b"\x1b[A", None),
            (b"\x1bOB", None),
            (b"\x1b[<64;10;5M", None),
            (b"\x1b[M !!", None),
            (b"\x1b]11;rgb:1/2/3\x1b\\", None),
            (b"\x1b[200~text\r\x1b[201~", Some(true)),
            (b"\x03", Some(false)),
        ];
        for (input, want) in rows {
            assert_eq!(leaves_unsent(input), want, "{input:?}");
        }
    }

    #[test]
    fn the_last_turn_end_says_if_a_task_is_scheduled() {
        let line = |n: u32| format!(r#"{{"event":"Stop","scheduled":{n}}}"#);
        assert_eq!(scheduled_in(&[line(0), line(2)]), Some(true));
        assert_eq!(scheduled_in(&[line(2), line(0)]), Some(false));
        assert_eq!(scheduled_in(&[r#"{"event":"Stop"}"#.to_owned()]), None);
    }
}
