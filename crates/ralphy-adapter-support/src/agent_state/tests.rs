use super::*;

/// A map for a vendor that sends an interrupt event (D7.4).
fn interrupting(line: &StatusLine) -> Option<Signal> {
    match line.event.as_str() {
        "Prompt" => Some(Signal::TurnStart),
        "Ask" => Some(Signal::Wait {
            kind: WaitKind::Permission,
            tool_use_id: Some("u1".into()),
            detail: "permission: Bash".into(),
        }),
        "Return" => Some(Signal::WaitEnd {
            tool_use_id: Some("u1".into()),
        }),
        "Interrupt" => Some(Signal::Interrupt),
        _ => None,
    }
}

/// D7.4: an interrupt is `done`, with its own cause, and it ends the wait.
#[test]
fn an_interrupt_is_done_and_ends_the_wait() {
    let mut fold = Fold::new();
    let line = |event: &str| StatusLine {
        event: event.into(),
        ts: event.into(),
        ..StatusLine::default()
    };
    let mut seen = Vec::new();
    for event in ["Prompt", "Ask", "Interrupt", "Return"] {
        let got = fold.apply(&line(event), interrupting);
        seen.push((got.map(|o| (o.state, o.cause)), fold.waiting()));
    }
    let permission = Some(WaitKind::Permission);
    assert_eq!(
        seen,
        [
            (Some((State::Working, None)), None),
            (Some((State::Waiting, None)), permission),
            (Some((State::Done, Some(Cause::Interrupt))), None),
            (Some((State::Working, None)), None),
        ]
    );
}

/// A map for a vendor that reports subagent starts and ends (E4).
fn subagents(line: &StatusLine) -> Option<Signal> {
    match line.event.as_str() {
        "Start" => Some(Signal::SessionBoundary),
        "Prompt" => Some(Signal::TurnStart),
        "Ask" => Some(Signal::Wait {
            kind: WaitKind::Permission,
            tool_use_id: None,
            detail: "permission".into(),
        }),
        "Stop" => Some(Signal::TurnEnd),
        "Tool" => Some(Signal::Work),
        "SubagentStart" => Some(Signal::SubagentStart),
        "SubagentStop" => Some(Signal::SubagentEnd),
        _ => None,
    }
}

/// A line of `event`, from the lead session `s1` or, with `agent`, from that
/// subagent.
fn from(event: &str, agent: Option<&str>) -> StatusLine {
    StatusLine {
        event: event.into(),
        session_id: Some("s1".into()),
        agent_id: agent.map(str::to_owned),
        ts: event.into(),
        ..StatusLine::default()
    }
}

/// The state, detail and cause each line gives, in order.
type Seen = Vec<Option<(State, Option<String>, Option<Cause>)>>;

fn fold_all(fold: &mut Fold, lines: &[StatusLine], map: MapFn) -> Seen {
    lines
        .iter()
        .map(|l| fold.apply(l, map).map(|o| (o.state, o.detail, o.cause)))
        .collect()
}

/// D7.7: a lead turn end with background tasks is `working`, with the count.
#[test]
fn a_turn_end_with_background_tasks_keeps_working() {
    let mut fold = Fold::new();
    let stop = StatusLine {
        background: Some(2),
        background_subagents: Some(1),
        ..from("Stop", None)
    };
    let seen = fold_all(&mut fold, &[from("Prompt", None), stop], subagents);
    let working = |detail: Option<&str>| Some((State::Working, detail.map(str::to_owned), None));
    assert_eq!(seen, [working(None), working(Some("1 subagent, 1 shell"))]);
}

/// E4: an open subagent keeps the lead's turn end `working`; its end after
/// the turn ended is `done`, a turn end.
#[test]
fn the_last_subagent_end_after_the_turn_end_is_done() {
    let mut fold = Fold::new();
    let lines = [
        from("Prompt", None),
        from("SubagentStart", Some("a1")),
        from("Stop", None),
        from("SubagentStop", Some("a1")),
    ];
    let seen = fold_all(&mut fold, &lines, subagents);
    assert_eq!(
        seen,
        [
            Some((State::Working, None, None)),
            None,
            Some((State::Working, Some("1 subagent".into()), None)),
            Some((State::Done, None, Some(Cause::TurnEnd))),
        ]
    );
}

/// E4: the lead works after its turn ended, so the last subagent end does
/// not finish the lead's new turn.
#[test]
fn a_subagent_end_after_the_lead_acted_is_working() {
    let mut fold = Fold::new();
    let lines = [
        from("Prompt", None),
        from("SubagentStart", Some("a1")),
        from("Stop", None),
        from("Tool", None),
        from("SubagentStop", Some("a1")),
    ];
    let seen = fold_all(&mut fold, &lines, subagents);
    assert_eq!(
        seen,
        [
            Some((State::Working, None, None)),
            None,
            Some((State::Working, Some("1 subagent".into()), None)),
            None,
            Some((State::Working, None, None)),
        ]
    );
}

/// E4: a lead session start closes every open subagent.
#[test]
fn a_session_boundary_closes_open_subagents() {
    let mut fold = Fold::new();
    let lines = [
        from("Prompt", None),
        from("SubagentStart", Some("a1")),
        from("Start", None),
        from("Prompt", None),
        from("Stop", None),
    ];
    let seen = fold_all(&mut fold, &lines, subagents);
    assert_eq!(seen[4], Some((State::Done, None, Some(Cause::TurnEnd))));
}

/// E4: a subagent's end behind an open `waiting` keeps the `waiting`, and the
/// wait's end gives back what the subagent's end decided.
#[test]
fn a_subagent_end_behind_a_wait_keeps_the_wait() {
    let mut fold = Fold::new();
    let lines = [
        from("Prompt", None),
        from("SubagentStart", Some("a1")),
        from("Stop", None),
        from("Ask", Some("a1")),
        from("SubagentStop", Some("a1")),
    ];
    let seen = fold_all(&mut fold, &lines, subagents);
    assert_eq!(
        seen[3],
        Some((State::Waiting, Some("permission".into()), None))
    );
    assert_eq!(seen[4], None, "the wait stays shown");
    assert_eq!(fold.waiting(), Some(WaitKind::Permission));
}
