use super::*;
use crate::runstate::{RunEvent, SkipKind, UsageLite};

fn ctx() -> SnapshotCtx {
    SnapshotCtx {
        runid: "01TESTRUNID".into(),
        pid: 4242,
        repo: "owner/repo".into(),
        branch: "afk/run-1".into(),
        started_at: "2026-07-24T10:00:00-03:00".into(),
        plan_path: ".ralphy/plan.md".into(),
    }
}

/// A 3-issue queue where only #1 and #2 ever entered the lifecycle.
fn two_of_three() -> RunState {
    let mut state = RunState::new("three issues", 3);
    state.apply(RunEvent::QueueBuilt {
        count: 3,
        order: vec![1, 2, 3],
        stop_before: Some(3),
        issues: serde_json::json!([
            {"number": 1, "title": "one"},
            {"number": 2, "title": "two"},
            {"number": 3, "title": "three"},
        ]),
        assignee_filter: None,
        scope: None,
    });
    state.apply(RunEvent::IssueStarted {
        number: 1,
        title: "one".into(),
    });
    state.apply(RunEvent::IssueClosed {
        number: 1,
        tokens: 0,
        invocations: 0,
        usage: UsageLite::default(),
    });
    state.apply(RunEvent::IssueStarted {
        number: 2,
        title: "two".into(),
    });
    state.apply(RunEvent::Executing {
        number: 2,
        budget_min: 45,
        model: "opus".into(),
        effort: Some("high".into()),
    });
    state
}

#[test]
fn project_merges_queue_order_with_folded_statuses() {
    let snap = project(&ctx(), &two_of_three(), &PlanProgress::default());
    assert_eq!(
        snap.issues
            .iter()
            .map(|i| i.status.as_str())
            .collect::<Vec<_>>(),
        ["done", "executing", "pending"],
        "the whole queue trail, not only the entered issues"
    );
    assert_eq!(
        snap.issues.iter().map(|i| i.number).collect::<Vec<_>>(),
        [1, 2, 3]
    );
    assert_eq!(
        snap.issues[2].title, "three",
        "a never-entered issue takes its title from the queue scope"
    );
    assert_eq!(snap.issues[1].model.as_deref(), Some("opus"));
    assert_eq!(snap.issues[1].budget_min, Some(45));
    assert_eq!(snap.queue.total, 3);
    assert_eq!(snap.queue.order, vec![1, 2, 3]);
    assert_eq!(snap.queue.stop_before, Some(3));
    assert_eq!(snap.phase.active, Some(2));
    assert_eq!(snap.phase.state, "executing");
    assert_eq!(
        snap.phase.since, None,
        "the projection has no clock — the writer stamps the phase anchor"
    );
    assert_eq!(snap.v, ralphy_run_snapshot::SNAPSHOT_VERSION);
    assert_eq!(snap.plan_path, ".ralphy/plan.md");
}

#[test]
fn project_carries_sleep_reset_and_target_epoch() {
    let mut state = two_of_three();
    state.apply(RunEvent::SleepStarted {
        reset: "14:30".into(),
        target_epoch: 1_700_000_000,
    });
    let snap = project(&ctx(), &state, &PlanProgress::default());
    assert_eq!(snap.phase.state, "sleeping");
    let sleep = snap.phase.sleep.expect("a sleep block");
    assert_eq!(sleep.reset.as_deref(), Some("14:30"));
    assert_eq!(sleep.target_epoch, 1_700_000_000);
}

#[test]
fn project_carries_skip_kind_and_blockers() {
    let mut state = RunState::new("t", 1);
    state.apply(RunEvent::QueueBuilt {
        count: 1,
        order: vec![9],
        stop_before: None,
        issues: serde_json::Value::Null,
        assignee_filter: None,
        scope: None,
    });
    state.apply(RunEvent::Skipped {
        number: 9,
        kind: SkipKind::BlockedBy,
        label: None,
        blockers: vec![7],
    });
    let snap = project(&ctx(), &state, &PlanProgress::default());
    assert_eq!(snap.issues[0].status, "skipped");
    assert_eq!(snap.issues[0].kind.as_deref(), Some("blocked_by"));
    assert_eq!(snap.issues[0].blocked_by, vec![7]);
}

#[test]
fn project_appends_a_folded_issue_outside_the_order() {
    // `--only-issue` runs an issue the built order never named.
    let mut state = RunState::new("t", 1);
    state.apply(RunEvent::IssueStarted {
        number: 71,
        title: "forced".into(),
    });
    let snap = project(&ctx(), &state, &PlanProgress::default());
    assert_eq!(snap.issues.len(), 1);
    assert_eq!(snap.issues[0].number, 71);
    assert_eq!(snap.issues[0].status, "planning");
}

#[test]
fn plan_block_carries_steps_and_issue() {
    // #2 is the active issue in `two_of_three()`.
    let plan = PlanProgress {
        issue: Some(2),
        steps: crate::plan_progress::parse_steps("- [ ] first step\n- [x] second step\n"),
    };
    let snap = project(&ctx(), &two_of_three(), &plan);
    assert_eq!(snap.plan.issue, Some(2));
    assert_eq!(snap.plan.steps.len(), 2);
    assert_eq!(snap.plan.steps[0].text, "first step");
    assert_eq!(snap.plan.steps[0].status, "open");
    assert_eq!(snap.plan.steps[1].status, "checked");
}

#[test]
fn a_previous_issues_plan_is_not_projected() {
    // Between issues `plan.md` still holds #1's plan; #2 is active. Without the
    // keying guard #1's steps would surface as #2's progress.
    let plan = PlanProgress {
        issue: Some(1),
        steps: crate::plan_progress::parse_steps("- [x] previous issue's step\n"),
    };
    let snap = project(&ctx(), &two_of_three(), &plan);
    assert_eq!(snap.plan, PlanBlock::default());
    assert_eq!(snap.plan.issue, None);
    assert_eq!(snap.plan.steps, Vec::<PlanStepBlock>::new());
}

/// Whether the flat object table `name` of `panel` (a `name: {` line up
/// to the first `}`) has a `key` entry, however it is indented or quoted.
fn panel_table_has(panel: &str, name: &str, key: &str) -> bool {
    let mut lines = panel
        .lines()
        .skip_while(|l| !l.trim_start().starts_with(&format!("{name}: {{")));
    assert!(lines.next().is_some(), "wb-runs.ts declares {name}");
    lines
        .take_while(|l| !l.contains('}'))
        .map(str::trim_start)
        .any(|l| l.starts_with(&format!("{key}:")) || l.starts_with(&format!("\"{key}\":")))
}

/// The closed-vocabulary gate for step statuses, the sibling of
/// [`every_issue_status_is_known_to_the_runs_panel`]: the document ships
/// `plan.steps[].status` as a string with no compiler between it and the panel.
// pin: every step status has a glyph and a label in the Runs panel —
// the panel is TypeScript and no test runs it with the Rust enum.
#[test]
fn every_step_status_is_known_to_the_runs_panel() {
    use crate::plan_progress::StepStatus;
    const PANEL: &str = include_str!("../../../../ralphy-daemon/assets/ui/wb-runs.ts");
    let all = [StepStatus::Open, StepStatus::Checked, StepStatus::Noticed];
    for status in all {
        // Exhaustiveness guard: a new variant stops this match compiling.
        match status {
            StepStatus::Open | StepStatus::Checked | StepStatus::Noticed => {}
        }
        let wire = status.wire();
        // BOTH tables, not "somewhere in the file": each wire word appears
        // once per table, so a whole-file `contains` stays green when one of
        // them loses the key and the panel silently falls back to `open`.
        for table in ["STEP_GLYPH", "STEP_LABEL"] {
            assert!(
                panel_table_has(PANEL, table, wire),
                "wb-runs.ts `{table}` has no `{wire}` key — the panel would fall back to open"
            );
        }
    }
}

/// Every `IssueStatus`, with an exhaustiveness guard: a new variant stops
/// this match compiling, so the pin below can never silently miss one.
fn all_statuses() -> Vec<IssueStatus> {
    let all = vec![
        IssueStatus::Planning,
        IssueStatus::Executing,
        IssueStatus::Planned,
        IssueStatus::Done,
        IssueStatus::Skipped,
        IssueStatus::Blocked,
        IssueStatus::Infeasible,
        IssueStatus::NeedsSplit,
        IssueStatus::NonGreen,
        IssueStatus::Hitl,
    ];
    for s in &all {
        match s {
            IssueStatus::Planning
            | IssueStatus::Executing
            | IssueStatus::Planned
            | IssueStatus::Done
            | IssueStatus::Skipped
            | IssueStatus::Blocked
            | IssueStatus::Infeasible
            | IssueStatus::NeedsSplit
            | IssueStatus::NonGreen
            | IssueStatus::Hitl => {}
        }
    }
    all
}

/// The closed-vocabulary gate (ADR-0047 §10, PRD #296's defect class): the
/// snapshot ships `status` as a string, and the Runs panel is the consumer
/// with no compiler between them. `planned` was missing from all three JS
/// tables and rendered as `○ pending`, undercounting the progress counter.
/// Its TERMINAL set must agree with `IssueStatus::is_terminal`.
// pin: the panel's terminal set agrees with IssueStatus::is_terminal —
// the panel is TypeScript and no test runs it with the Rust enum.
#[test]
fn every_issue_status_is_known_to_the_runs_panel() {
    const PANEL: &str = include_str!("../../../../ralphy-daemon/assets/ui/wb-runs.ts");
    // The formatter may put the set on one line or one name per line, so
    // the text runs from the declaration to the `])` that closes it.
    let terminal_start = PANEL
        .find("TERMINAL: new Set([")
        .expect("wb-runs.ts declares a TERMINAL set");
    let terminal_set = PANEL
        .split_at(terminal_start)
        .1
        .split("])")
        .next()
        .expect("split always yields a first part");
    for status in all_statuses() {
        let wire = status_wire(status);
        assert_eq!(
            terminal_set.contains(&format!("\"{wire}\"")),
            status.is_terminal(),
            "wb-runs.ts TERMINAL disagrees with IssueStatus::is_terminal on `{wire}`"
        );
    }
}

/// An idle reap is kept on the issue that was active, and only on it.
#[test]
fn an_idle_reap_projects_on_the_active_issue() {
    let mut state = two_of_three();
    state.apply(RunEvent::IdleReaped { idle_minutes: 20 });
    let snap = project(&ctx(), &state, &PlanProgress::default());
    assert_eq!(
        snap.issues
            .iter()
            .map(|i| (i.number, i.idle_reaped))
            .collect::<Vec<_>>(),
        [(1, false), (2, true), (3, false)]
    );
}

/// ADR-0059 §2: `phase.agent` mirrors the fold's agent state, is absent
/// without one (so an older reader and a hook-less vendor see the
/// pre-0059 document), and survives the JSON round trip with `detail`
/// omitted when `None`.
#[test]
fn phase_agent_projects_the_folded_state_and_is_absent_without_one() {
    let mut state = two_of_three();
    let plan = PlanProgress::default();
    let doc = project(&ctx(), &state, &plan);
    assert!(doc.phase.agent.is_none());
    let json = serde_json::to_string(&doc).unwrap();
    assert!(!json.contains("\"agent\""), "{json}");

    state.apply(RunEvent::AgentState {
        state: "waiting".into(),
        since: "2026-09-15T10:00:00-03:00".into(),
        detail: None,
    });
    let doc = project(&ctx(), &state, &plan);
    let agent = doc.phase.agent.as_ref().expect("agent block");
    assert_eq!(agent.state, "waiting");
    assert_eq!(agent.since, "2026-09-15T10:00:00-03:00");
    assert_eq!(agent.detail, None);
    let json = serde_json::to_string(&doc).unwrap();
    assert!(json.contains("\"agent\":{\"state\":\"waiting\""), "{json}");
    assert!(
        !json.contains("\"detail\""),
        "an absent detail is not written: {json}"
    );
    let back: RunSnapshot = serde_json::from_str(&json).unwrap();
    assert_eq!(back.phase.agent, doc.phase.agent);
    assert_eq!(doc.phase.state, "executing", "phase.state untouched");
}

#[test]
fn the_snapshot_carries_the_tokens_of_each_phase() {
    let mut state = RunState::new("one issue", 1);
    state.apply(RunEvent::IssueStarted {
        number: 7,
        title: "seven".into(),
    });
    let plan = PlanProgress::default();
    assert_eq!(
        project(&ctx(), &state, &plan).tokens,
        Vec::<PhaseTokens>::new()
    );

    state.apply(RunEvent::PlanWritten {
        number: 7,
        open_steps: 2,
        usage: UsageLite {
            input: 1200,
            ..UsageLite::default()
        },
        steps: Vec::new(),
    });
    let doc = project(&ctx(), &state, &plan);
    assert_eq!(
        doc.tokens,
        vec![PhaseTokens {
            issue: Some(7),
            phase: "plan".into(),
            input: 1200,
            ..PhaseTokens::default()
        }]
    );

    state.apply(RunEvent::IssueClosed {
        number: 7,
        tokens: 0,
        invocations: 1,
        usage: UsageLite {
            output: 300,
            cache_creation: 5,
            ..UsageLite::default()
        },
    });
    let doc = project(&ctx(), &state, &plan);
    let phases: Vec<&str> = doc.tokens.iter().map(|t| t.phase.as_str()).collect();
    assert_eq!(phases, ["plan", "execute"]);
    let execute = doc.tokens.get(1).expect("execute entry");
    assert_eq!((execute.output, execute.cache_write), (300, 5));
}
