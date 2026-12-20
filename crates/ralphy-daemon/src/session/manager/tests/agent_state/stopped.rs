//! A turn that a usage limit or another error ended: what the agent block
//! says, and the turn end it does not count.

use super::*;
use crate::agent_state::Stopped;

const PROMPT: &str = "{\"event\":\"UserPromptSubmit\",\"session_id\":\"s1\",\"ts\":\"t0\"}\n";

/// A Claude turn that failed for `failure`.
fn failed(failure: &str) -> String {
    format!(
        "{{\"event\":\"StopFailure\",\"session_id\":\"s1\",\"failure\":\"{failure}\",\
         \"resets_at\":\"2026-12-20T20:07:00Z\",\"ts\":\"t1\"}}\n"
    )
}

#[test]
fn a_turn_the_usage_limit_ended_says_so_until_the_next_prompt() {
    let dir = tempfile::tempdir().expect("temp dir");
    let (path, mut tail, mut status) = claude_tail(dir.path());
    let mut blocks = Vec::new();
    for (i, line) in (0u64..).zip([PROMPT, &failed("limit"), PROMPT, &failed("error")]) {
        append(&path, line);
        status.on_tick(&tail.read_lines(), at(i), None);
        let block = status.shown_at(at(i)).expect("a state");
        blocks.push((block.state, block.stopped, block.resets_at));
    }
    let word = |w: &str| Some(w.to_owned());
    assert_eq!(
        blocks,
        [
            (word("working"), None, None),
            (
                word("done"),
                Some(Stopped::Limit),
                word("2026-12-20T20:07:00Z")
            ),
            (word("working"), None, None),
            (word("done"), Some(Stopped::Error), None),
        ]
    );
    assert_eq!(status.turn_ends(), None, "a failed turn is not a turn end");
}
