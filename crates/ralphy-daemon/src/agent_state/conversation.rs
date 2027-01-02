//! The conversation a console can continue, from its launch and its hook lines
//! (ADR-0083 D22).

use serde::{Deserialize, Serialize};

use super::fold::StatusLine;
use super::HookVendor;

/// The vendor's id of a console's conversation. It can resume that
/// conversation, so no reply carries it.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub(crate) struct Conversation {
    pub(crate) id: String,
    /// Whether the vendor can open it again. Claude Code 2.1.353 has no
    /// conversation for a launch id before the first prompt.
    pub(crate) can_continue: bool,
    /// The agent had a scheduled task at its last turn end. Claude Code opens
    /// its tasks again with the conversation.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub(crate) scheduled: bool,
}

impl Conversation {
    /// The conversation of a launch that was given `id`.
    pub(crate) fn launched(id: String) -> Self {
        Self {
            id,
            can_continue: false,
            scheduled: false,
        }
    }

    /// The conversation a launch opens: one it continues can continue again.
    pub(crate) fn of_launch(launch: crate::session::LaunchConversation) -> Self {
        Self {
            id: launch.id,
            can_continue: launch.continued,
            scheduled: false,
        }
    }

    fn continuing(id: String) -> Self {
        Self {
            id,
            can_continue: true,
            scheduled: false,
        }
    }
}

/// What a hook line of the console's lead says of its conversation.
enum Step {
    /// A new conversation opened; it has no prompt yet.
    Opened(String),
    /// A prompt was sent in this conversation, if it is the known one.
    Prompted(String),
    /// The agent works in this conversation, which exists: a change inside
    /// the agent (`/clear`, `/resume`) counts at once, since waiting would
    /// reopen the conversation that the operator left.
    Entered(String),
}

/// What `line` of `vendor` says of the conversation, by the measurements of
/// ADR-0083 (amendments of 2026-12-20, 2026-12-22, 2027-01-01 and 2027-01-02).
fn step(vendor: HookVendor, line: &StatusLine) -> Option<Step> {
    if line.agent_id.is_some() {
        return None;
    }
    let id = line.session_id.clone()?;
    match vendor {
        HookVendor::Claude | HookVendor::Codex | HookVendor::Copilot => session_step(line, id),
        // agy sends `SessionStart` with the first prompt of a new
        // conversation, and the id of the conversation on each prompt.
        HookVendor::Antigravity => match line.event.as_str() {
            "SessionStart" => Some(Step::Opened(id)),
            "PreInvocation" => Some(Step::Entered(id)),
            _ => None,
        },
        // The plugin names a lead session when it first sees it, and each
        // busy line of the lead carries its id.
        HookVendor::OpenCode => match line.event.as_str() {
            "session.created" => Some(Step::Opened(id)),
            "session.status" => Some(Step::Entered(id)),
            _ => None,
        },
        HookVendor::Grok => grok_step(line, id),
        HookVendor::Kimi => None,
    }
}

/// Claude Code, Codex and Copilot name their hooks alike. Codex and Copilot
/// send `SessionStart` with the first prompt; the source of a new conversation
/// is `new` in Copilot (1.0.129).
fn session_step(line: &StatusLine, id: String) -> Option<Step> {
    match (line.event.as_str(), line.source.as_deref()) {
        ("SessionStart", None | Some("startup" | "new")) => Some(Step::Opened(id)),
        ("SessionStart", Some(_)) => Some(Step::Entered(id)),
        ("UserPromptSubmit", _) => Some(Step::Prompted(id)),
        _ => None,
    }
}

/// Grok Build (2.0.31) names its hooks as Claude Code does, but the
/// `SessionStart` of a conversation can come after its first prompt, and a
/// return to a conversation the window still holds sends only the prompt.
fn grok_step(line: &StatusLine, id: String) -> Option<Step> {
    match line.event.as_str() {
        "UserPromptSubmit" => Some(Step::Entered(id)),
        _ => session_step(line, id),
    }
}

/// Whether the turn source of `vendor` reports the conversation, so a console
/// with no conversation at launch learns it from its lines.
fn reports_conversation(vendor: HookVendor) -> bool {
    match vendor {
        HookVendor::Claude
        | HookVendor::Codex
        | HookVendor::Copilot
        | HookVendor::Antigravity
        | HookVendor::Grok
        | HookVendor::OpenCode => true,
        HookVendor::Kimi => false,
    }
}

/// The conversation of one console, and whether it changed since the last
/// [`take_moved`](Self::take_moved).
#[derive(Debug)]
pub(crate) struct Tracked {
    vendor: Option<HookVendor>,
    now: Option<Conversation>,
    moved: bool,
}

impl Tracked {
    /// The conversation of a console of `vendor` that `launched` opened, when
    /// Ralphy follows one: a launch gave it, or the turn source reports it.
    pub(crate) fn follow(
        vendor: Option<HookVendor>,
        launched: Option<Conversation>,
    ) -> Option<Self> {
        let follows = launched.is_some() || vendor.is_some_and(reports_conversation);
        follows.then_some(Self {
            vendor,
            now: launched,
            moved: false,
        })
    }

    pub(crate) fn read(&mut self, lines: &[String]) {
        let Some(vendor) = self.vendor else {
            return;
        };
        for line in lines.iter().filter_map(|l| StatusLine::parse(l.trim())) {
            let next = step(vendor, &line).and_then(|s| self.after(s));
            if let Some(next) = next.filter(|next| self.now.as_ref() != Some(next)) {
                self.now = Some(next);
                self.moved = true;
            }
        }
    }

    fn after(&self, step: Step) -> Option<Conversation> {
        let known = |id: &str| self.now.as_ref().is_some_and(|c| c.id == id);
        match step {
            Step::Opened(id) => (!known(&id)).then(|| Conversation::launched(id)),
            Step::Prompted(id) => known(&id).then(|| self.continuing(id)),
            Step::Entered(id) => Some(self.continuing(id)),
        }
    }

    /// The conversation `id`, which can continue; the known one keeps what is
    /// known of its scheduled tasks.
    fn continuing(&self, id: String) -> Conversation {
        let known = self.now.as_ref().filter(|c| c.id == id);
        Conversation {
            scheduled: known.is_some_and(|c| c.scheduled),
            ..Conversation::continuing(id)
        }
    }

    pub(crate) fn scheduled(&self) -> bool {
        self.now.as_ref().is_some_and(|c| c.scheduled)
    }

    pub(crate) fn set_scheduled(&mut self, scheduled: bool) {
        if let Some(now) = self.now.as_mut().filter(|c| c.scheduled != scheduled) {
            now.scheduled = scheduled;
            self.moved = true;
        }
    }

    pub(crate) fn can_continue(&self) -> bool {
        self.now.as_ref().is_some_and(|c| c.can_continue)
    }

    pub(crate) fn take_moved(&mut self) -> Option<Conversation> {
        std::mem::take(&mut self.moved).then(|| self.now.clone())?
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
        let launched = Some(Conversation::launched("a".to_owned()));
        read(HookVendor::Claude, launched, lines)
    }

    fn read(
        vendor: HookVendor,
        launched: Option<Conversation>,
        lines: &[String],
    ) -> Option<(String, bool)> {
        let mut tracked = Tracked::follow(Some(vendor), launched).expect("a followed console");
        tracked.read(lines);
        tracked.take_moved().map(|c| (c.id, c.can_continue))
    }

    fn plain(event: &str, id: &str) -> String {
        format!(r#"{{"event":"{event}","session_id":"{id}","ts":"t"}}"#)
    }

    /// agy, `OpenCode` and Codex take no id at launch: the turn source gives
    /// it with the first prompt, and the id of each later prompt is the conversation
    /// the agent is in, also after `/clear` or `/resume` inside it.
    #[test]
    fn an_agent_with_no_launch_id_learns_it_from_its_turn_source() {
        let id = |s: &str| Some((s.to_owned(), true));
        for (vendor, opened, prompt) in [
            (HookVendor::Antigravity, "SessionStart", "PreInvocation"),
            (HookVendor::OpenCode, "session.created", "session.status"),
        ] {
            let first = [plain(opened, "a")];
            assert_eq!(read(vendor, None, &first), Some(("a".to_owned(), false)));
            let prompted = [plain(opened, "a"), plain(prompt, "a")];
            assert_eq!(read(vendor, None, &prompted), id("a"), "{vendor:?}");
            let resumed = [plain(prompt, "a"), plain(prompt, "b")];
            assert_eq!(read(vendor, None, &resumed), id("b"), "{vendor:?}");
            let again = Some(Conversation::continuing("a".to_owned()));
            assert_eq!(read(vendor, again, &[plain(prompt, "a")]), None);
        }
        let codex = HookVendor::Codex;
        let first = [plain("SessionStart", "a")];
        assert_eq!(read(codex, None, &first), Some(("a".to_owned(), false)));
        let new = [
            plain("SessionStart", "a"),
            plain("UserPromptSubmit", "a"),
            plain("SessionStart", "b"),
            plain("UserPromptSubmit", "b"),
        ];
        assert_eq!(read(codex, None, &new), id("b"));
        assert!(Tracked::follow(Some(HookVendor::Kimi), None).is_none());
    }

    /// Copilot 1.0.129 names the source of a new conversation `new`. After
    /// `/clear` or `/resume` inside it, the next prompt names the conversation.
    #[test]
    fn a_copilot_conversation_can_continue_after_its_first_prompt() {
        let copilot = |lines: &[String]| read(HookVendor::Copilot, None, lines);
        let opened = [line("SessionStart", "new", "a")];
        assert_eq!(copilot(&opened), Some(("a".to_owned(), false)));
        let [opened] = opened;
        let mut lines = vec![opened, plain("UserPromptSubmit", "a")];
        assert_eq!(copilot(&lines), Some(("a".to_owned(), true)));
        lines.push(line("SessionStart", "new", "b"));
        lines.push(plain("UserPromptSubmit", "b"));
        assert_eq!(copilot(&lines), Some(("b".to_owned(), true)));
        lines.push(line("SessionStart", "resume", "a"));
        assert_eq!(copilot(&lines), Some(("a".to_owned(), true)));
    }

    /// Grok Build 2.0.31 can send the first prompt before `SessionStart`, and
    /// for an id it does not know it opens a new conversation.
    #[test]
    fn a_grok_conversation_can_continue_after_its_first_prompt() {
        let grok = |from: Conversation, lines: &[String]| read(HookVendor::Grok, Some(from), lines);
        let new = || Conversation::launched("a".to_owned());
        let can = |id: &str| Some((id.to_owned(), true));
        let (open, prompt) = (
            line("SessionStart", "new", "a"),
            plain("UserPromptSubmit", "a"),
        );
        assert_eq!(grok(new(), std::slice::from_ref(&open)), None);
        assert_eq!(grok(new(), &[open.clone(), prompt.clone()]), can("a"));
        assert_eq!(grok(new(), &[prompt.clone(), open]), can("a"));
        let second = [
            prompt.clone(),
            plain("UserPromptSubmit", "b"),
            line("SessionStart", "new", "b"),
        ];
        assert_eq!(grok(new(), &second), can("b"));
        let [one, two, three] = second;
        assert_eq!(grok(new(), &[one, two, three, prompt]), can("a"));
        let kept = Conversation::continuing("gone".to_owned());
        let other = [line("SessionStart", "new", "x")];
        assert_eq!(grok(kept, &other), Some(("x".to_owned(), false)));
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
