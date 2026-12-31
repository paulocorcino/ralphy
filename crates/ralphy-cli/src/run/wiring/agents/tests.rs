use clap::ValueEnum;
use ralphy_agent_antigravity::AntigravitySettings;
use ralphy_agent_claude::ClaudeSettings;
use ralphy_agent_copilot::CopilotSettings;
use ralphy_agent_cursor::CursorSettings;

use super::super::tests::run_args;
use super::super::{resolve_antigravity, resolve_copilot, resolve_cursor};
use super::*;

fn claude() -> ResolvedClaude {
    ResolvedClaude {
        plan_model: String::new(),
        default_exec_model: String::new(),
        max_minutes_per_issue: 30,
        remote_control: false,
        run_without_guard_proof: false,
    }
}

fn budget() -> Budget {
    Budget {
        run_deadline: None,
        max_minutes_per_issue: 30,
        idle_minutes: 20,
    }
}

/// Each adapter gets the effort of each phase, also the ones that ignore it.
#[test]
fn every_adapter_gets_the_effort_of_each_phase() {
    let args = run_args(&["--plan-effort", "high", "--exec-effort", "low"]);
    let effort = ResolvedEffort::from_run(&args, &ClaudeSettings::default()).unwrap();
    let copilot = resolve_copilot(None, None, &CopilotSettings::default());
    let agy = resolve_antigravity(None, None, effort, &AntigravitySettings::default());
    let dir = || PathBuf::from("run");
    let built = [
        format!("{:?}", claude_agent(&args, &claude(), effort, dir())),
        format!("{:?}", codex_agent(&args, effort, dir(), &budget())),
        format!("{:?}", copilot_agent(&copilot, effort, dir(), &budget())),
        format!("{:?}", kimi_agent(&args, effort, dir(), &budget())),
        format!(
            "{:?}",
            opencode_agent(&args, None, effort, dir(), &budget())
        ),
        format!("{:?}", antigravity::agent(&agy, &claude(), dir(), None, 20)),
    ];
    for shown in built {
        for field in [
            r#"plan_effort: Some("high")"#,
            r#"exec_effort: Some("low")"#,
        ] {
            assert!(shown.contains(field), "{field} missing: {shown}");
        }
    }
}

/// One agent is built once; a split pair is built once for each role, from the
/// same builder, and the executor names the run.
#[test]
fn a_run_builds_the_executor_and_a_different_planner() {
    let args = run_args(&[]);
    let budget = budget();
    let built = std::cell::RefCell::new(Vec::new());
    let build = |which: CliAgent| -> Box<dyn Agent> {
        built.borrow_mut().push(which);
        let cursor = resolve_cursor(None, None, &CursorSettings::default());
        match which {
            CliAgent::Cursor => Box::new(cursor_agent(&cursor, PathBuf::from("run"), &budget)),
            _ => Box::new(CodexAgent::new(
                exec_model_flag(&args),
                PathBuf::from("run"),
            )),
        }
    };
    assert_eq!(
        run_agent(CliAgent::Codex, CliAgent::Codex, build).name(),
        "codex"
    );
    assert_eq!(built.take(), [CliAgent::Codex]);
    assert_eq!(
        run_agent(CliAgent::Cursor, CliAgent::Codex, build).name(),
        "codex"
    );
    assert_eq!(built.take(), [CliAgent::Codex, CliAgent::Cursor]);
}

/// `--agent <name>` must reach that vendor's REAL adapter, not fall through to
/// another one: the composition root's match is the last place the wiring can
/// go silently wrong (ADR-0042 D1). Every agent the CLI accepts, built from a
/// parsed `run`.
#[test]
fn build_agent_builds_every_agent_the_cli_accepts() {
    for agent in CliAgent::value_variants() {
        let name = agent.cli_name();
        let args = run_args(&["--agent", name]);
        assert_eq!(args.agent, *agent, "{name}");
        let none = ResolvedEffort::from_run(&args, &ClaudeSettings::default()).unwrap();
        let built = build_agent(
            *agent,
            &args,
            PathBuf::from("/run"),
            None,
            None,
            &claude(),
            none,
            &resolve_copilot(None, None, &CopilotSettings::default()),
            &resolve_cursor(None, None, &CursorSettings::default()),
            &resolve_antigravity(None, None, none, &AntigravitySettings::default()),
            Some(0),
        );
        assert_eq!(built.name(), name, "--agent {name} built another adapter");
    }
}
