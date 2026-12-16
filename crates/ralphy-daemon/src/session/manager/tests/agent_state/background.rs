//! A background task after the lead's turn end: the count on the agent block,
//! and the turn end it does not count.

use super::*;

/// A Claude `Stop` from the session `s1` with `tasks` background tasks, all
/// subagents; `None` sends no `background` key.
fn stop(tasks: Option<u32>, ts: &str) -> String {
    let counts = tasks.map_or(String::new(), |n| {
        format!(",\"background\":{n},\"background_subagents\":{n}")
    });
    format!("{{\"event\":\"Stop\",\"session_id\":\"s1\"{counts},\"ts\":\"{ts}\"}}\n")
}

/// A Claude prompt from the session `s1`.
fn prompt(ts: &str) -> String {
    format!("{{\"event\":\"UserPromptSubmit\",\"session_id\":\"s1\",\"ts\":\"{ts}\"}}\n")
}

/// Append each of `lines` to the status file, one tick per line, and give
/// the agent block after each tick.
fn ticks(lines: &[String]) -> (AgentStatus, Vec<crate::agent_state::AgentState>) {
    let dir = tempfile::tempdir().expect("temp dir");
    let (path, mut tail, mut status) = claude_tail(dir.path());
    let mut blocks = Vec::new();
    for (i, line) in (0u64..).zip(lines) {
        append(&path, line);
        status.on_tick(&tail.read_lines(), at(i), None);
        blocks.push(status.shown_at(at(i)).expect("a state"));
    }
    (status, blocks)
}

#[test]
fn the_agent_block_carries_the_background_count() {
    let (_, blocks) = ticks(&[prompt("t0"), stop(Some(1), "t1"), stop(None, "t2")]);
    let shown: Vec<_> = blocks
        .iter()
        .map(|b| (b.state.as_deref(), b.background))
        .collect();
    assert_eq!(
        shown,
        [
            (Some("working"), None),
            (Some("working"), Some(1)),
            (Some("done"), None)
        ]
    );
}

#[test]
fn the_agent_block_says_which_tasks_are_subagents_and_when_only_they_work() {
    let mixed = "{\"event\":\"Stop\",\"session_id\":\"s1\",\"background\":3,\
        \"background_subagents\":1,\"ts\":\"t1\"}\n";
    let tool = "{\"event\":\"PreToolUse\",\"session_id\":\"s1\",\
        \"tool_name\":\"Bash\",\"ts\":\"t2\"}\n";
    let (_, blocks) = ticks(&[prompt("t0"), mixed.to_owned(), tool.to_owned()]);
    let shown: Vec<_> = blocks
        .iter()
        .map(|b| (b.background, b.background_subagents, b.only_background))
        .collect();
    assert_eq!(
        shown,
        [
            (None, None, false),
            (Some(3), Some(1), true),
            (Some(3), Some(1), false)
        ]
    );
}

#[test]
fn the_time_of_a_working_agent_counts_from_when_it_began_to_work() {
    let lines = [
        prompt("t0"),
        stop(Some(2), "t1"),
        prompt("t2"),
        stop(None, "t3"),
        prompt("t4"),
    ];
    let (_, blocks) = ticks(&lines);
    let since: Vec<_> = blocks.iter().map(|b| b.since.as_str()).collect();
    assert_eq!(since, ["t0", "t0", "t0", "t3", "t4"]);
}

#[test]
fn a_stop_with_background_tasks_is_not_a_turn_end() {
    let (status, _) = ticks(&[prompt("t0"), stop(Some(1), "t1")]);
    assert_eq!(status.turn_ends(), None, "the done mark does not fire");
    let (status, _) = ticks(&[prompt("t0"), stop(Some(1), "t1"), stop(Some(0), "t2")]);
    assert_eq!(status.turn_ends(), Some((1, "t2")));
}
