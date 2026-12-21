//! The Antigravity map: one line of `ralphy hook status antigravity` in, one
//! fold signal out (ADR-0086 D9, ADR-0040 Amendment 4). Only the daemon folds
//! these lines, so there is no adapter copy; the fixture
//! `tests/fixtures/antigravity_agent_state_mapping.json` pins the map.

use super::fold::{Signal, StatusLine};

/// The Antigravity map, over the six events of the owned root's hooks file.
/// `SessionStart` comes with the first prompt of a new conversation, not at
/// launch, and makes that conversation the lead; a resumed conversation sends
/// none. `agy` sends no event for a permission wait or an interrupt, so no
/// line maps to `Wait` or `Interrupt`.
pub(super) fn antigravity_signal(line: &StatusLine) -> Option<Signal> {
    let signal = match line.event.as_str() {
        "SessionStart" => Signal::SessionBoundary,
        "PreInvocation" | "PreToolUse" | "PostToolUse" | "PostInvocation" => Signal::Work,
        "Stop" => match line.failure.as_deref() {
            Some("limit") => Signal::LimitReached,
            Some(_) => Signal::TurnFailed,
            None => Signal::TurnEnd,
        },
        _ => return None,
    };
    Some(signal)
}

#[cfg(test)]
mod tests {
    use super::super::fold::{Fold, State};
    use super::*;

    /// D7.7: an agy turn end that is not fully idle is `working`, and with no
    /// count its detail says only that a background task runs.
    #[test]
    fn a_stop_that_is_not_fully_idle_reads_background_task() {
        let mut fold = Fold::new();
        let line = |event: &str, busy: bool| StatusLine {
            event: event.into(),
            session_id: Some("c1".into()),
            background_busy: busy,
            ts: event.into(),
            ..StatusLine::default()
        };
        fold.apply(&line("PreInvocation", false), antigravity_signal);
        let stop = fold.apply(&line("Stop", true), antigravity_signal);
        let got = stop.map(|o| (o.state, o.detail));
        assert_eq!(got, Some((State::Working, Some("background task".into()))));
        assert_eq!(fold.background(), None, "agy gives no count");
    }
}
