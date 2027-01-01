use clap::ValueEnum;
use ralphy_agent_antigravity::AntigravitySettings;
use ralphy_agent_claude::ClaudeSettings;
use ralphy_agent_copilot::CopilotSettings;
use ralphy_agent_grok::GrokSettings;

use super::super::tests::{no_effort, run_args};
use super::super::{resolve_antigravity, resolve_copilot, resolve_grok};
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
    let mut flags = vec!["--plan-effort", "high", "--exec-effort", "low"];
    flags.extend(["--exec-variant", "fast"]);
    let args = run_args(&flags);
    let effort = RunEffort::from_run(&args, &ClaudeSettings::default()).unwrap();
    let copilot = resolve_copilot(None, None, effort, &CopilotSettings::default());
    let agy = resolve_antigravity(None, None, effort, &AntigravitySettings::default());
    let dir = || PathBuf::from("run");
    let built = [
        format!("{:?}", claude_agent(&args, &claude(), effort, dir())),
        format!("{:?}", codex_agent(&args, effort, dir(), &budget())),
        format!("{:?}", copilot_agent(&copilot, dir(), &budget())),
        format!("{:?}", kimi_agent(&args, effort, dir(), &budget())),
        format!(
            "{:?}",
            opencode_agent(&args, None, effort, dir(), &budget())
        ),
        format!("{:?}", antigravity::agent(&agy, &claude(), dir(), None, 20)),
    ];
    // OpenCode keeps its own word beside the effort (ADR-0044 D8).
    let [.., opencode, _] = &built;
    assert!(opencode.contains(r#"variant: Some("fast")"#), "{opencode}");
    for shown in built {
        for field in [
            r#"plan_effort: Some("high")"#,
            r#"exec_effort: Some("low")"#,
        ] {
            assert!(shown.contains(field), "{field} missing: {shown}");
        }
    }
}

/// The plan and the execute effort of one agent.
type Efforts = (&'static str, &'static str);

/// Copilot and Antigravity use their own effort before Claude's; the flag wins
/// over both. The other phase agent of a split run still gets Claude's.
#[test]
fn an_own_effort_key_wins_over_the_claude_key() {
    let shared = ClaudeSettings {
        plan_effort: Some("medium".into()),
        exec_effort: Some("low".into()),
        ..Default::default()
    };
    let copilot = CopilotSettings {
        plan_effort: Some("xhigh".into()),
        exec_effort: Some("high".into()),
        ..Default::default()
    };
    let agy = AntigravitySettings {
        plan_effort: Some("xhigh".into()),
        exec_effort: Some("high".into()),
        ..Default::default()
    };
    let shown = |flags: &[&str]| {
        let args = run_args(flags);
        let effort = RunEffort::from_run(&args, &shared).unwrap();
        let copilot = resolve_copilot(None, None, effort, &copilot);
        let agy = resolve_antigravity(None, None, effort, &agy);
        let dir = || PathBuf::from("run");
        [
            format!("{:?}", copilot_agent(&copilot, dir(), &budget())),
            format!("{:?}", antigravity::agent(&agy, &claude(), dir(), None, 20)),
            format!("{:?}", codex_agent(&args, effort, dir(), &budget())),
        ]
    };
    let own = ("xhigh", "high");
    // (flags, the plan and execute effort of Copilot, Antigravity and Codex)
    let rows: [(&[&str], [Efforts; 3]); 2] = [
        (&[], [own, own, ("medium", "low")]),
        (
            &["--plan-effort", "low", "--exec-effort", "max"],
            [("low", "max"); 3],
        ),
    ];
    for (flags, want) in rows {
        for (agent, (plan, exec)) in shown(flags).iter().zip(want) {
            for field in [
                format!(r#"plan_effort: Some("{plan}")"#),
                format!(r#"exec_effort: Some("{exec}")"#),
            ] {
                assert!(
                    agent.contains(&field),
                    "{flags:?}: {field} missing: {agent}"
                );
            }
        }
    }
}

/// One agent is built once; a split pair is built once for each role, from the
/// same builder, and the executor names the run.
#[test]
fn a_run_builds_the_executor_and_a_different_planner() {
    let args = run_args(&[]);
    let budget = budget();
    let asked = std::cell::RefCell::new(Vec::new());
    let build = |which: CliAgent| -> Box<dyn Agent> {
        asked.borrow_mut().push(which);
        let dir = PathBuf::from("run");
        if which == CliAgent::Grok {
            let grok = resolve_grok(None, None, no_effort(), &GrokSettings::default());
            return Box::new(grok_agent(&grok, dir, &budget));
        }
        Box::new(CodexAgent::new(exec_model_flag(&args), dir))
    };
    assert_eq!(
        run_agent(CliAgent::Codex, CliAgent::Codex, build).name(),
        "codex"
    );
    assert_eq!(asked.take(), [CliAgent::Codex]);
    assert_eq!(
        run_agent(CliAgent::Grok, CliAgent::Codex, build).name(),
        "codex"
    );
    assert_eq!(asked.take(), [CliAgent::Codex, CliAgent::Grok]);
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
        let none = RunEffort::from_run(&args, &ClaudeSettings::default()).unwrap();
        let built = build_agent(
            *agent,
            &args,
            PathBuf::from("/run"),
            None,
            None,
            &claude(),
            none,
            &resolve_copilot(None, None, none, &CopilotSettings::default()),
            &resolve_grok(None, None, no_effort(), &GrokSettings::default()),
            &resolve_antigravity(None, None, none, &AntigravitySettings::default()),
            Some(0),
        );
        assert_eq!(built.name(), name, "--agent {name} built another adapter");
    }
}
