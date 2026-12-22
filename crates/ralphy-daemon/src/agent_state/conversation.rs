//! The conversation a console can continue, from its launch and its hook lines
//! (ADR-0083 D22).

use serde::{Deserialize, Serialize};

use super::fold::StatusLine;

/// The vendor's id of a console's conversation. It can resume that
/// conversation, so no reply carries it.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub(crate) struct Conversation {
    pub(crate) id: String,
    /// Whether the vendor can open it again. Claude Code 2.1.353 has no
    /// conversation for a launch id before the first prompt.
    pub(crate) can_continue: bool,
}

impl Conversation {
    /// The conversation of a launch that was given `id`.
    pub(crate) fn launched(id: String) -> Self {
        Self {
            id,
            can_continue: false,
        }
    }

    /// The conversation a launch opens: one it continues can continue again.
    pub(crate) fn of_launch(launch: crate::session::LaunchConversation) -> Self {
        Self {
            id: launch.id,
            can_continue: launch.continued,
        }
    }

    /// This conversation after `line`. A change inside the agent (`/clear`,
    /// `/resume`) counts at once: to wait for a prompt would reopen the
    /// conversation that the operator left.
    fn after(&self, line: &StatusLine) -> Option<Self> {
        let id = line.session_id.clone()?;
        match (line.event.as_str(), line.source.as_deref()) {
            _ if line.agent_id.is_some() => None,
            ("SessionStart", None | Some("startup")) => (id != self.id).then(|| Self::launched(id)),
            ("SessionStart", Some(_)) => Some(Self {
                id,
                can_continue: true,
            }),
            ("UserPromptSubmit", _) if id == self.id => Some(Self {
                id,
                can_continue: true,
            }),
            _ => None,
        }
    }
}

/// The conversation of one console, and whether it changed since the last
/// [`take_moved`](Self::take_moved).
#[derive(Debug)]
pub(crate) struct Tracked {
    now: Conversation,
    moved: bool,
}

impl Tracked {
    pub(crate) fn new(now: Conversation) -> Self {
        Self { now, moved: false }
    }

    pub(crate) fn read(&mut self, lines: &[String]) {
        for line in lines.iter().filter_map(|l| StatusLine::parse(l.trim())) {
            if let Some(next) = self.now.after(&line).filter(|next| *next != self.now) {
                self.now = next;
                self.moved = true;
            }
        }
    }

    pub(crate) fn take_moved(&mut self) -> Option<Conversation> {
        std::mem::take(&mut self.moved).then(|| self.now.clone())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn line(event: &str, source: &str, id: &str) -> String {
        format!(r#"{{"event":"{event}","source":"{source}","session_id":"{id}","ts":"t"}}"#)
    }

    /// The id and `can_continue` after `lines`, when they changed something.
    fn after(lines: &[String]) -> Option<(String, bool)> {
        let mut tracked = Tracked::new(Conversation::launched("a".to_owned()));
        tracked.read(lines);
        tracked.take_moved().map(|c| (c.id, c.can_continue))
    }

    #[test]
    fn a_launch_can_continue_after_its_first_prompt() {
        let start = line("SessionStart", "startup", "a");
        assert_eq!(after(std::slice::from_ref(&start)), None);
        let prompt = line("UserPromptSubmit", "", "a");
        assert_eq!(after(&[start, prompt]), Some(("a".to_owned(), true)));
    }

    #[test]
    fn a_change_inside_the_agent_counts_at_once() {
        let prompt = line("UserPromptSubmit", "", "a");
        let clear = line("SessionStart", "clear", "b");
        let resume = line("SessionStart", "resume", "a");
        let cleared = [prompt, clear];
        assert_eq!(after(&cleared), Some(("b".to_owned(), true)));
        let [prompt, clear] = cleared;
        assert_eq!(
            after(&[prompt, clear, resume]),
            Some(("a".to_owned(), true))
        );
    }

    #[test]
    fn a_line_of_a_subagent_or_another_session_changes_nothing() {
        let other = line("UserPromptSubmit", "", "b");
        let subagent = concat!(
            r#"{"event":"SessionStart","source":"resume","#,
            r#""session_id":"b","agent_id":"x","ts":"t"}"#
        );
        assert_eq!(after(&[other, subagent.to_owned()]), None);
    }
}
