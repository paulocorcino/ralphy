//! The rule of the idle-time trigger: what holds a console, and how long it
//! was idle (ADR-0083 amendment 2026-12-23 (2), D3).

use std::time::{Duration, SystemTime};

use serde::{Deserialize, Serialize};

use crate::session::{AskFirst, Deactivation};

/// Why the daemon does not deactivate a console by itself.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum IdleBlocker {
    AlwaysOn,
    /// The conversation cannot continue after its process ends.
    ConversationEnds,
    /// The agent is in a turn, or its background tasks run.
    Working,
    Waiting,
    /// The daemon cannot say what the agent does.
    UnknownState,
    /// A work process runs, or the processes were not read yet.
    WorkProcesses,
    ScheduledTasks,
    /// An attention request of the console is open.
    OpenRequest,
    /// Text was typed or pasted, and Enter did not follow.
    UnsentText,
}

/// What the rule reads of one console.
#[derive(Debug, Clone, Copy)]
pub(super) struct Facts<'a> {
    pub(super) offer: &'a Deactivation,
    pub(super) used: Use,
    /// Whether the processes in a container were read; true with no container.
    pub(super) processes_read: bool,
    pub(super) unsent_text: bool,
}

/// The first reason that holds the console, if any.
pub(super) fn blocker(facts: Facts<'_>) -> Option<IdleBlocker> {
    let held = [
        (facts.used.open_request, IdleBlocker::OpenRequest),
        (facts.unsent_text, IdleBlocker::UnsentText),
        (!facts.processes_read, IdleBlocker::WorkProcesses),
    ];
    let own = || held.iter().find(|(holds, _)| *holds).map(|(_, why)| *why);
    if facts.used.always_on {
        return Some(IdleBlocker::AlwaysOn);
    }
    match facts.offer {
        Deactivation::Blocked { .. } => Some(IdleBlocker::UnknownState),
        Deactivation::Ready { ask } => ask.first().copied().map(of_question).or_else(own),
    }
}

/// What a manual Deactivate asks about first holds the console here.
fn of_question(ask: AskFirst) -> IdleBlocker {
    match ask {
        AskFirst::ConversationEnds => IdleBlocker::ConversationEnds,
        AskFirst::Working => IdleBlocker::Working,
        AskFirst::Waiting => IdleBlocker::Waiting,
        AskFirst::WorkProcesses => IdleBlocker::WorkProcesses,
        AskFirst::ScheduledTasks => IdleBlocker::ScheduledTasks,
        AskFirst::UnknownState => IdleBlocker::UnknownState,
    }
}

/// What a use of the console changes: another value starts the clock again.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) struct Use {
    pub(super) turns: u64,
    pub(super) last_input: Option<SystemTime>,
    /// To open or dismiss a request is an act of the operator, and so is the
    /// Always on switch.
    pub(super) open_request: bool,
    pub(super) always_on: bool,
}

/// How long one console was idle.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) struct Clock {
    used: Use,
    pub(super) idle: Duration,
}

impl Clock {
    /// The clock after `passed` more time, for a console last used at `used`.
    pub(super) fn after(before: Option<Clock>, used: Use, passed: Duration) -> Clock {
        let idle = match before {
            Some(clock) if clock.used == used => clock.idle + passed,
            _ => Duration::ZERO,
        };
        Clock { used, idle }
    }

    /// Whether the console had no use but `used` for the time `limit`.
    pub(super) fn stands_at(self, used: Use, limit: Duration) -> bool {
        self.used == used && self.idle >= limit
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::session::Blocked;

    const UNUSED: Use = Use {
        turns: 0,
        last_input: None,
        open_request: false,
        always_on: false,
    };

    fn free(offer: &Deactivation) -> Facts<'_> {
        Facts {
            offer,
            used: UNUSED,
            processes_read: true,
            unsent_text: false,
        }
    }

    #[test]
    fn each_fact_of_the_console_holds_it() {
        let offer = Deactivation::Ready { ask: Vec::new() };
        let ready = free(&offer);
        let starting = Deactivation::Blocked {
            why: Blocked::Starting,
        };
        let rows = [
            (ready, None),
            (
                Facts {
                    used: Use {
                        always_on: true,
                        ..UNUSED
                    },
                    ..ready
                },
                Some(IdleBlocker::AlwaysOn),
            ),
            (
                Facts {
                    used: Use {
                        open_request: true,
                        ..UNUSED
                    },
                    ..ready
                },
                Some(IdleBlocker::OpenRequest),
            ),
            (
                Facts {
                    unsent_text: true,
                    ..ready
                },
                Some(IdleBlocker::UnsentText),
            ),
            (
                Facts {
                    processes_read: false,
                    ..ready
                },
                Some(IdleBlocker::WorkProcesses),
            ),
            (free(&starting), Some(IdleBlocker::UnknownState)),
        ];
        for (facts, want) in rows {
            assert_eq!(blocker(facts), want, "{facts:?}");
        }
    }

    #[test]
    fn what_a_manual_deactivate_asks_about_holds_the_console() {
        let ask = Deactivation::Ready {
            ask: vec![AskFirst::ScheduledTasks],
        };
        assert_eq!(blocker(free(&ask)), Some(IdleBlocker::ScheduledTasks));
    }

    #[test]
    fn a_use_starts_the_clock_again() {
        let minute = Duration::from_secs(60);
        let used = Use {
            turns: 1,
            last_input: Some(SystemTime::UNIX_EPOCH),
            open_request: true,
            always_on: true,
        };
        let first = Clock::after(None, used, minute);
        assert_eq!(first.idle, Duration::ZERO);
        let second = Clock::after(Some(first), used, minute);
        assert_eq!(second.idle, minute);
        let changes = [
            Use { turns: 2, ..used },
            Use {
                last_input: Some(SystemTime::UNIX_EPOCH + minute),
                ..used
            },
            Use {
                open_request: false,
                ..used
            },
            Use {
                always_on: false,
                ..used
            },
        ];
        for again in changes {
            let clock = Clock::after(Some(second), again, minute);
            assert_eq!(clock.idle, Duration::ZERO, "{again:?}");
        }
    }
}
