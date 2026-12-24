//! The idle consoles now, with no wait for the idle time: the operator reads
//! the list and deactivates them together (ADR-0083 amendment 2026-12-23 (3)).

use std::collections::BTreeSet;
use std::sync::Arc;
use std::time::{Duration, SystemTime, UNIX_EPOCH};

use super::{seen, Look};
use crate::session::{ConsoleUse, IdleEnd, SessionId, SessionInfo, SessionManager};

/// A turn that ended this short a time ago holds its console: the attention
/// tick opens the notice the operator asked for within a few seconds, and the
/// end of the console would remove it.
const NOTICE_OPENS_WITHIN: Duration = Duration::from_secs(10);

/// The consoles of a list that the operator read, and when it was read.
#[derive(serde::Deserialize)]
pub(crate) struct Listed {
    pub(crate) ids: BTreeSet<SessionId>,
    /// [`IdleNow::listed_at`] of that list.
    pub(crate) listed_at: u64,
}

/// A console that nothing holds.
pub(crate) struct IdleConsole {
    pub(crate) info: SessionInfo,
    used: ConsoleUse,
}

impl IdleConsole {
    fn last_use(&self) -> SystemTime {
        let started = UNIX_EPOCH + Duration::from_secs(self.info.started_at);
        [self.used.last_input, self.used.last_turn_end]
            .into_iter()
            .flatten()
            .fold(started, SystemTime::max)
    }

    /// How long ago the console was last used. The time that the computer
    /// slept counts here.
    pub(crate) fn idle(&self, now: SystemTime) -> Duration {
        now.duration_since(self.last_use()).unwrap_or_default()
    }

    /// Whether the operator saw it in `list`, and nothing used it since.
    fn is_as_in(&self, list: &Listed) -> bool {
        list.ids.contains(&self.info.id) && unix_millis(self.last_use()) < list.listed_at
    }
}

/// The agent consoles of this daemon, by what holds them now.
pub(crate) struct IdleNow {
    /// The time before the consoles were read.
    pub(crate) at: SystemTime,
    pub(crate) idle: Vec<IdleConsole>,
    /// How many consoles something holds.
    pub(crate) awake: usize,
}

impl IdleNow {
    /// `at` in milliseconds, as the page sends it back.
    pub(crate) fn listed_at(&self) -> u64 {
        unix_millis(self.at)
    }
}

fn unix_millis(at: SystemTime) -> u64 {
    let since = at.duration_since(UNIX_EPOCH).unwrap_or_default();
    u64::try_from(since.as_millis()).unwrap_or(u64::MAX)
}

/// Read the processes of each agent console, then what holds it at the time
/// `at`. It blocks: nothing keeps the processes read while the trigger is off.
pub(crate) fn idle_now(sessions: &SessionManager, look: &Look, at: SystemTime) -> IdleNow {
    let registry = sessions.registry();
    for info in sessions.list() {
        if info.deactivation.is_some() {
            registry.resync(info.id);
            registry.sample_once(info.id);
        }
    }
    let mut now = IdleNow {
        at,
        idle: Vec::new(),
        awake: 0,
    };
    for SessionInfo { id, .. } in sessions.list() {
        // The use is read before the facts, so a use after them is found.
        let (Some(used), Some(info)) = (sessions.console_use(id), sessions.get(id)) else {
            continue;
        };
        let notice_opens = used
            .last_turn_end
            .is_some_and(|end| at < end + NOTICE_OPENS_WITHIN);
        match seen(sessions, &info, look) {
            Some(console) if console.held.is_none() && !notice_opens => {
                now.idle.push(IdleConsole { info, used });
            }
            Some(_) => now.awake += 1,
            None => {}
        }
    }
    now
}

/// Deactivate the consoles of `idle` that `list` shows and that nothing used
/// since. Returns how many ended.
pub(crate) async fn deactivate_all(
    sessions: &Arc<SessionManager>,
    idle: Vec<IdleConsole>,
    list: &Listed,
) -> usize {
    let ends = idle
        .into_iter()
        .filter(|console| console.is_as_in(list))
        .map(|console| async move {
            let id = console.info.id;
            let end = IdleEnd {
                used: console.used,
                minutes: None,
            };
            // `idle_now` found that the console is not Always on.
            let ended = sessions.deactivate_idle(id, |_| false, end).await;
            if let Err(why) = &ended {
                tracing::warn!(session = id, ?why, "an idle console was not deactivated");
            }
            ended.is_ok()
        });
    let ended = futures_util::future::join_all(ends).await;
    ended.into_iter().filter(|ok| *ok).count()
}

#[cfg(test)]
mod tests {
    use std::collections::HashSet;

    use super::*;
    use crate::auto_sleep::tests::{finished_console, Console, STOP};
    use crate::session::AskFirst;

    const HOUR: Duration = Duration::from_hours(1);
    const PROMPT: &str = r#"{"event":"UserPromptSubmit","session_id":"c1","ts":"t"}"#;

    fn list(console: &Console, at: SystemTime) -> IdleNow {
        let look = Look {
            always_on: BTreeSet::new(),
            open_requests: HashSet::new(),
        };
        idle_now(&console.manager, &look, at)
    }

    /// The operator uses the console before the daemon ends it, and while the
    /// page shows the list.
    #[tokio::test(flavor = "multi_thread")]
    async fn a_console_used_after_the_list_keeps_running() {
        let dir = tempfile::tempdir().expect("a temp dir");
        let console = finished_console(dir.path()).await;
        let shown = list(&console, SystemTime::now());
        assert_eq!((shown.idle.len(), shown.awake), (1, 0));
        let mut listed = Listed {
            ids: BTreeSet::from([console.id]),
            listed_at: shown.listed_at(),
        };
        console.attachment.write(b"\x1b[A").expect("a key");
        let again = list(&console, SystemTime::now());
        assert_eq!(again.idle.len(), 1, "a key does not hold the console");
        assert_eq!(
            deactivate_all(&console.manager, again.idle, &listed).await,
            0,
            "used while the page showed the list"
        );
        listed.listed_at = u64::MAX;
        assert_eq!(
            deactivate_all(&console.manager, shown.idle, &listed).await,
            0,
            "used after the daemon read it"
        );
        assert!(console.runs());
    }

    #[tokio::test(flavor = "multi_thread")]
    async fn a_turn_that_just_ended_holds_the_console() {
        let dir = tempfile::tempdir().expect("a temp dir");
        let console = finished_console(dir.path()).await;
        console.hook(PROMPT, &[AskFirst::Working]).await;
        console.hook(STOP, &[]).await;
        let used = console.manager.console_use(console.id).expect("it runs");
        let end = used.last_turn_end.expect("the turn ended");
        let rows = [(9, (0, 1)), (10, (1, 0))];
        for (secs, want) in rows {
            let now = list(&console, end + Duration::from_secs(secs));
            assert_eq!((now.idle.len(), now.awake), want, "{secs} s after the end");
        }
    }

    #[tokio::test(flavor = "multi_thread")]
    async fn the_idle_time_starts_at_the_last_use() {
        let dir = tempfile::tempdir().expect("a temp dir");
        let console = finished_console(dir.path()).await;
        console.hook(PROMPT, &[AskFirst::Working]).await;
        let before = unix_millis(SystemTime::now());
        console.hook(STOP, &[]).await;
        let used = console.manager.console_use(console.id).expect("it runs");
        let end = unix_millis(used.last_turn_end.expect("the turn ended"));
        let turn = before..=unix_millis(SystemTime::now());
        assert!(turn.contains(&end), "{end} is not in {turn:?}");

        let mut info = console.manager.get(console.id).expect("it runs");
        info.started_at = 3600;
        let hours = |n: u32| Some(UNIX_EPOCH + HOUR * n);
        let rows = [
            (None, None, 9),
            (hours(4), None, 6),
            (None, hours(5), 5),
            (hours(7), hours(5), 3),
            (hours(11), None, 0),
        ];
        for (last_input, last_turn_end, want) in rows {
            let used = ConsoleUse {
                turns: 1,
                last_turn_end,
                last_input,
                unsent_text: false,
            };
            let info = info.clone();
            let idle = IdleConsole { info, used }.idle(UNIX_EPOCH + HOUR * 10);
            assert_eq!(idle, HOUR * want, "{used:?}");
        }
    }
}
