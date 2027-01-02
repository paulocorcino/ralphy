//! The conversations a Grok Build window has open, read from the vendor's list
//! `active_sessions.json`. A conversation keeps the hooks of the window that
//! created it, so one from outside Ralphy sends no line here (measured with
//! 2.0.31).

use std::collections::HashSet;
use std::path::PathBuf;
use std::time::{Duration, SystemTime};

use serde::Deserialize;

use crate::agent_state::fold::StatusLine;

/// The reason while the window shows a conversation with no hooks.
pub(crate) const OUTSIDE_REASON: &str = "This conversation began outside Ralphy, and Grok Build \
    sends no state for it. Start a new conversation with `/new` to see the state here.";

/// How long a new conversation may take to send its first line.
const FIRST_LINE_WITHIN: Duration = Duration::from_secs(5);

#[derive(Debug, Deserialize)]
struct Row {
    session_id: String,
    pid: u32,
    opened_at: String,
}

/// The conversation that the window opened last.
#[derive(Debug)]
struct Newest {
    session: String,
    opened: SystemTime,
}

/// The open conversations of the window of process `pid`.
#[derive(Debug)]
pub(crate) struct OpenSessions {
    list: PathBuf,
    pid: u32,
    changed: Option<SystemTime>,
    newest: Option<Newest>,
    /// The conversations that sent a line.
    heard: HashSet<String>,
    /// When a conversation that sends lines started or got a prompt.
    led: Option<SystemTime>,
}

impl OpenSessions {
    pub(crate) fn new(list: PathBuf, pid: u32) -> Self {
        OpenSessions {
            list,
            pid,
            changed: None,
            newest: None,
            heard: HashSet::new(),
            led: None,
        }
    }

    /// Whether the window shows a conversation that sends no line, after the
    /// `lines` of the tick at `now`. A return to one that was already open
    /// changes nothing in the list, so it is not seen.
    pub(crate) fn outside(&mut self, lines: &[String], now: SystemTime) -> bool {
        for line in lines.iter().filter_map(|line| StatusLine::parse(line)) {
            self.hear(line, now);
        }
        self.reload();
        self.newest.as_ref().is_some_and(|newest| {
            let waited = now.duration_since(newest.opened).unwrap_or_default();
            waited > FIRST_LINE_WITHIN
                && !self.heard.contains(&newest.session)
                && self.led.is_none_or(|led| led < newest.opened)
        })
    }

    fn hear(&mut self, line: StatusLine, now: SystemTime) {
        let leads = matches!(line.event.as_str(), "SessionStart" | "UserPromptSubmit");
        if leads && line.agent_id.is_none() {
            self.led = Some(now);
        }
        self.heard.extend(line.session_id);
    }

    /// Read the list again when it changed. Another program writes it, so a
    /// list that cannot be read keeps what the last one said.
    fn reload(&mut self) {
        let changed = std::fs::metadata(&self.list).and_then(|m| m.modified());
        let Some(changed) = changed.ok().filter(|at| self.changed != Some(*at)) else {
            return;
        };
        let text = std::fs::read(&self.list).unwrap_or_default();
        let Ok(rows) = serde_json::from_slice::<Vec<Row>>(&text) else {
            return;
        };
        self.changed = Some(changed);
        self.newest = rows
            .into_iter()
            .filter(|row| row.pid == self.pid)
            .filter_map(|row| {
                Some(Newest {
                    opened: time_of(&row.opened_at)?,
                    session: row.session_id,
                })
            })
            .max_by_key(|row| row.opened);
    }
}

fn time_of(text: &str) -> Option<SystemTime> {
    let (at, _) = ralphy_time::parse_rfc3339(text).ok()?;
    let millis = u64::try_from(at.as_millisecond()).ok()?;
    Some(SystemTime::UNIX_EPOCH + Duration::from_millis(millis))
}

#[cfg(test)]
mod tests {
    use super::*;

    const AT: [&str; 3] = [
        "2027-01-02T00:35:09.029630381Z",
        "2027-01-02T00:35:20.509321029Z",
        "2027-01-02T00:35:29.510371346Z",
    ];

    fn after(at: &str, secs: u64) -> SystemTime {
        time_of(at).expect("a time") + Duration::from_secs(secs)
    }

    fn line(event: &str, session: &str) -> Vec<String> {
        vec![format!(r#"{{"event":"{event}","session_id":"{session}"}}"#)]
    }

    /// The list as recorded: a new conversation, one from outside with
    /// `/resume`, then `/new`. Another window has its own row.
    #[test]
    fn a_conversation_from_outside_is_seen_until_another_one_gets_a_prompt() {
        let dir = tempfile::tempdir().expect("a temp dir");
        let list = dir.path().join("active_sessions.json");
        let open = |ids: &[&str]| {
            let mut rows: Vec<_> = ids
                .iter()
                .zip(AT)
                .map(|(id, at)| serde_json::json!({"session_id": id, "pid": 7, "opened_at": at}))
                .collect();
            rows.push(serde_json::json!({"session_id": "x", "pid": 8, "opened_at": AT[2]}));
            std::fs::write(&list, serde_json::to_vec(&rows).expect("JSON")).expect("the list");
            let newer = SystemTime::now()
                + Duration::from_secs(1) * u32::try_from(ids.len()).expect("a few");
            let file = std::fs::File::options().write(true).open(&list);
            file.and_then(|f| f.set_modified(newer)).expect("its time");
        };
        let mut window = OpenSessions::new(list.clone(), 7);
        assert!(!window.outside(&[], after(AT[0], 0)), "no list yet");
        open(&["own"]);
        // The line can come a moment before the vendor writes the row.
        let before = after(AT[0], 0) - Duration::from_secs(1);
        assert!(!window.outside(&line("SessionStart", "own"), before));
        assert!(!window.outside(&[], after(AT[0], 9)), "it sent a line");

        open(&["own", "outside"]);
        assert!(
            !window.outside(&[], after(AT[1], 4)),
            "its line may still come"
        );
        assert!(window.outside(&[], after(AT[1], 6)));
        // The turn that ran in the first conversation ends.
        assert!(window.outside(&line("Stop", "own"), after(AT[1], 7)));
        let prompt = line("UserPromptSubmit", "own");
        assert!(!window.outside(&prompt, after(AT[1], 8)), "back to it");

        open(&["own", "outside", "new"]);
        assert!(!window.outside(&line("SessionStart", "new"), after(AT[2], 1)));
        assert!(!window.outside(&[], after(AT[2], 9)));
    }
}
