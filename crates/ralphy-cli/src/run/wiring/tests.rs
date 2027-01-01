use super::*;

#[test]
fn operating_branch_derives_per_mode() {
    // `new` mode cuts a fresh `afk/run-<stamp>` regardless of the current branch.
    assert_eq!(
        operating_branch(BranchMode::New, "20260703-120000", Some("feature")),
        "afk/run-20260703-120000"
    );
    // `current` mode reports the current branch verbatim.
    assert_eq!(
        operating_branch(BranchMode::Current, "20260703-120000", Some("feature")),
        "feature"
    );
    // `current` mode with no resolvable current branch degrades to empty.
    assert_eq!(
        operating_branch(BranchMode::Current, "20260703-120000", None),
        ""
    );
}

#[test]
fn plan_agent_defaults_to_the_executor_when_omitted() {
    // Omitted `--plan-agent` resolves to `--agent`, keeping single-agent runs
    // unchanged; an explicit flag overrides it (any combination allowed).
    assert_eq!(
        resolve_plan_agent(None, CliAgent::Claude),
        CliAgent::Claude,
        "absent flag equals --agent"
    );
    assert_eq!(
        resolve_plan_agent(Some(CliAgent::Claude), CliAgent::OpenCode),
        CliAgent::Claude,
        "explicit --plan-agent overrides --agent"
    );
}
/// A run whose executor or planner CLI is absent aborts, naming the missing
/// CLI and the flags that chose it; with both present it proceeds.
#[test]
fn check_agents_present_gates_executor_and_planner() {
    type Locate = fn(CliAgent) -> bool;
    // (case, executor, planner, locator, words of the refusal; `None` is Ok)
    type Row<'a> = (&'a str, CliAgent, CliAgent, Locate, Option<&'a [&'a str]>);
    let rows: [Row<'_>; 3] = [
        (
            "executor absent",
            CliAgent::Claude,
            CliAgent::Claude,
            |_| false,
            Some(&["claude", "--agent", "--plan-agent"]),
        ),
        (
            "planner absent",
            CliAgent::Claude,
            CliAgent::Codex,
            |a| a == CliAgent::Claude,
            Some(&["codex"]),
        ),
        (
            "both present",
            CliAgent::Claude,
            CliAgent::Codex,
            |_| true,
            None,
        ),
    ];
    for (case, executor, planner, locate, refusal) in rows {
        let result = check_agents_present(executor, planner, locate);
        match refusal {
            None => assert!(result.is_ok(), "{case}: {result:?}"),
            Some(words) => {
                let err = result.expect_err(case);
                for word in words {
                    assert!(err.contains(word), "{case}: must mention {word}: {err}");
                }
            }
        }
    }
}
/// `check_agents_present` asks the locator per agent, not per selector name, and
/// its message names the selector the operator typed. Cursor's selector is
/// `cursor`, but its binary is `cursor-agent`/`agent`, so a name-keyed probe
/// finds nothing (ADR-0042 D14). The locator here is the test's own; the pin
/// below covers the one `preflight_agents` passes.
#[test]
fn check_agents_present_uses_the_given_locator() {
    let by_binary = |a: CliAgent| match a {
        // Stands in for `locate_cursor`, which finds the real install.
        CliAgent::Cursor => true,
        // Stands in for `locate_program`, which never finds a `cursor` binary.
        CliAgent::Claude
        | CliAgent::Codex
        | CliAgent::Copilot
        | CliAgent::Kimi
        | CliAgent::OpenCode
        | CliAgent::Antigravity => false,
    };
    assert!(check_agents_present(CliAgent::Cursor, CliAgent::Cursor, by_binary).is_ok());

    // And the message still names the SELECTOR the operator typed.
    let err = check_agents_present(CliAgent::Cursor, CliAgent::Cursor, |_| false).unwrap_err();
    assert!(err.contains("cursor"), "{err}");
}

/// The run probes Cursor and `OpenCode` through their own locators, so detection
/// and the spawn agree. `preflight_agents` has no locator seam, so this reads
/// the call inside its body. Kept: no other test fails when the arm is swapped.
// pin: preflight_agents reads the real machine and has no locator seam.
#[test]
fn preflight_agents_probes_cursor_and_opencode_with_their_locators() {
    let source = include_str!("../wiring.rs");
    let start = source
        .find("pub(crate) fn preflight_agents(")
        .expect("preflight_agents is defined");
    let rest = source.split_at(start).1;
    // A free fn: its closing brace is the first line that starts with `}`.
    let end = rest
        .find("\n}")
        .expect("preflight_agents has a closing brace");
    let body: String = rest.split_at(end).0.split_whitespace().collect();
    for arm in [
        "CliAgent::Cursor=>ralphy_agent_cursor::locate_cursor().is_some(),",
        "CliAgent::OpenCode=>ralphy_proc_util::opencode::locate_opencode().is_some(),",
        "ralphy_proc_util::cursor::refuse_grok_build(program.as_deref())?;",
    ] {
        assert!(
            body.contains(arm),
            "preflight_agents must keep `{arm}`: {body}"
        );
    }
}

/// Each phase's model: its own flag wins over the persisted `copilot.*_model`,
/// which is used when the flag is absent; nothing anywhere is `None`.
#[test]
fn resolve_copilot_models_per_phase() {
    let persisted_plan = ralphy_agent_copilot::CopilotSettings {
        plan_model: Some("persisted".into()),
        ..Default::default()
    };
    let bare = ralphy_agent_copilot::CopilotSettings::default();
    // (case, plan flag, exec flag, settings, plan model, exec model)
    let rows = [
        (
            "flag wins",
            Some("flag"),
            None,
            &persisted_plan,
            Some("flag"),
            None,
        ),
        (
            "persisted when the flag is absent",
            None,
            None,
            &persisted_plan,
            Some("persisted"),
            None,
        ),
        ("both unset", None, None, &bare, None, None),
        (
            "flags map per phase",
            Some("p"),
            Some("e"),
            &bare,
            Some("p"),
            Some("e"),
        ),
    ];
    for (case, plan, exec, settings, want_plan, want_exec) in rows {
        let resolved = resolve_copilot(
            plan.map(str::to_owned),
            exec.map(str::to_owned),
            no_effort(),
            settings,
        );
        assert_eq!(resolved.plan_model.as_deref(), want_plan, "{case}: plan");
        assert_eq!(resolved.exec_model.as_deref(), want_exec, "{case}: exec");
    }
}
/// Model flags must not leak into the effort fields.
#[test]
fn a_copilot_model_flag_is_not_an_effort() {
    let persisted = ralphy_agent_copilot::CopilotSettings {
        plan_effort: Some("high".into()),
        exec_effort: Some("low".into()),
        ..Default::default()
    };
    let resolved = resolve_copilot(Some("p".into()), Some("e".into()), no_effort(), &persisted);
    assert_eq!(resolved.plan_effort, Some("high".into()));
    assert_eq!(resolved.exec_effort, Some("low".into()));

    let bare = resolve_copilot(
        Some("p".into()),
        Some("e".into()),
        no_effort(),
        &ralphy_agent_copilot::CopilotSettings::default(),
    );
    assert_eq!(bare.plan_effort, None, "a model flag is not an effort");
    assert_eq!(bare.exec_effort, None);
}

/// D7's hatch reaches the agent only from settings.json, and defaults off.
#[test]
fn resolve_copilot_allow_builtin_mcps_comes_from_settings_only() {
    let bare = resolve_copilot(
        Some("p".into()),
        Some("e".into()),
        no_effort(),
        &ralphy_agent_copilot::CopilotSettings::default(),
    );
    assert!(!bare.allow_builtin_mcps, "the hatch defaults off");

    let persisted = ralphy_agent_copilot::CopilotSettings {
        allow_builtin_mcp_servers_i_understand_the_risk: true,
        ..Default::default()
    };
    assert!(resolve_copilot(None, None, no_effort(), &persisted).allow_builtin_mcps);
}
/// ADR-0042 has NO persisted Cursor model keys: `--model` is mandatory on this
/// vendor (D4), so there is no "unset" state to persist — the phase flags are
/// the whole model axis, and `None` becomes `--model auto` in the adapter.
/// This is the deliberate difference from `resolve_copilot`.
#[test]
fn resolve_cursor_takes_its_models_from_the_flags_only() {
    // (case, plan flag, exec flag)
    let rows = [
        ("flags", Some("composer-2.5"), Some("composer-2.5-fast")),
        ("no flags", None, None),
    ];
    for (case, plan, exec) in rows {
        let resolved = resolve_cursor(
            plan.map(str::to_owned),
            exec.map(str::to_owned),
            &ralphy_agent_cursor::CursorSettings::default(),
        );
        assert_eq!(resolved.plan_model.as_deref(), plan, "{case}: plan");
        assert_eq!(resolved.exec_model.as_deref(), exec, "{case}: exec");
    }
}

/// D6's hatch reaches the agent only from settings.json, and defaults off — a
/// per-run flag would make uploading the repository a one-keystroke decision.
#[test]
fn resolve_cursor_allow_indexing_comes_from_settings_only() {
    let bare = resolve_cursor(
        Some("p".into()),
        Some("e".into()),
        &ralphy_agent_cursor::CursorSettings::default(),
    );
    assert!(!bare.allow_indexing, "the hatch defaults off");

    let persisted = ralphy_agent_cursor::CursorSettings {
        allow_codebase_indexing_i_understand_the_risk: true,
    };
    assert!(resolve_cursor(None, None, &persisted).allow_indexing);
}

/// Both tokens leave the process environment, so no child inherits either.
/// nextest runs each test in its own process, so the env change is isolated.
#[test]
fn strip_secret_tokens_from_env_removes_both() {
    std::env::set_var(events::config::TOKEN_ENV, "sink-bearer");
    std::env::set_var(telegram::config::TOKEN_ENV, "bot-token");
    strip_secret_tokens_from_env();
    assert!(std::env::var(events::config::TOKEN_ENV).is_err());
    assert!(std::env::var(telegram::config::TOKEN_ENV).is_err());
}

fn no_effort() -> RunEffort {
    let claude = ralphy_agent_claude::ClaudeSettings::default();
    RunEffort::from_run(&run_args(&[]), &claude).expect("no effort is set")
}

pub(super) fn run_args(extra: &[&str]) -> RunArgs {
    use clap::Parser;
    let words = ["ralphy", "run"].into_iter().chain(extra.iter().copied());
    let cli = crate::cli::Cli::try_parse_from(words).expect("the run arguments parse");
    let crate::cli::Command::Run(args) = cli.command else {
        panic!("not a run command");
    };
    *args
}

/// `--only-issue` alone forces that one issue.
#[test]
fn the_only_issue_is_the_forced_set() {
    assert_eq!(forced_issue_set(&run_args(&["--only-issue", "4"])), [4]);
}

/// `--issues` forces the issues in the order given, and no flag forces none.
#[test]
fn the_issues_flag_is_the_forced_set_verbatim() {
    assert_eq!(
        forced_issue_set(&run_args(&["--issues", "5,3,9"])),
        [5, 3, 9]
    );
    assert_eq!(forced_issue_set(&run_args(&[])), Vec::<u64>::new());
}
