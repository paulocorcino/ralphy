use super::*;
use std::path::{Path, PathBuf};

pub(crate) use ralphy_adapter_support::source_scan::{code_of, production_text};

/// The body of the function whose header starts with `header`; the pin names a
/// function that must exist.
pub(crate) fn fn_body<'a>(code: &'a str, header: &str) -> &'a str {
    ralphy_adapter_support::source_scan::find_fn_body(code, header)
        .unwrap_or_else(|| panic!("no balanced function starts with {header:?}"))
}

/// ADR-0040 Tier 1: adapter tests are inline `#[cfg(test)] mod tests`. The one
/// exception is the quota read-out (ADR-0098 D2): `tests/quota.rs` runs a test
/// child binary, which only an integration test can find, and `tests/fixtures`
/// holds the recorded reply.
#[test]
fn no_tests_directory() {
    let dir = Path::new(env!("CARGO_MANIFEST_DIR")).join("tests");
    let entries = fs::read_dir(&dir).into_iter().flatten().flatten();
    let mut names: Vec<String> = entries
        .map(|e| e.file_name().to_string_lossy().into_owned())
        .collect();
    names.sort();
    assert_eq!(
        names,
        ["fixtures", "quota.rs"],
        "adapter tests stay inline (ADR-0040 Tier 1)"
    );
}

#[test]
fn prompt_plan_copilot_has_no_execution_model_line() {
    assert!(
        !PROMPT_PLAN_COPILOT.contains("## Execution model"),
        "the Copilot plan prompt must drop the complexity tier line (D6)"
    );
}

/// The hatch is the ONLY thing that turns a connected builtin server from a
/// run-failing violation into a pass — the same stream, the two agents.
#[test]
fn escape_hatch_suppresses_the_connected_failure() {
    let stream = concat!(
        r#"{"type":"session.mcp_servers_loaded","data":{"servers":[{"name":"github-mcp-server","#,
        r#""status":"connected","source":"builtin","transport":"http"}]},"ephemeral":true}"#,
        "\n"
    );
    let strict = CopilotAgent::new(None, PathBuf::from("/run"));
    let err = strict
        .check_builtin_mcps(stream, true)
        .expect_err("a connected builtin must fail the run by default");
    assert!(err.to_string().contains("github-mcp-server"), "{err}");

    let permissive = CopilotAgent::new(None, PathBuf::from("/run")).with_allow_builtin_mcps(true);
    assert!(
        permissive.check_builtin_mcps(stream, true).is_ok(),
        "the operator's explicit hatch must suppress the failure"
    );
    // …and the hatch does not blanket-suppress: it is not a "skip all checks"
    // switch for a stream that never carried a receipt either way.
    assert!(permissive.check_builtin_mcps("", true).is_ok());
    assert!(
        strict.check_builtin_mcps("", true).is_err(),
        "an absent receipt still fails closed by default"
    );
}

/// The guard is only worth its tests if it is actually WIRED. Every D7 test
/// calls the predicate directly, and no test here builds a `Workspace`, so
/// `plan`/`execute` are invisible to the suite — deleting both call sites
/// would leave everything green and silently turn ADR-0041 D7 into a no-op.
/// This pins the call sites in the source, the same mechanism
/// `no_direct_command_new` and `runstate/capture.rs` use. Fragments are
/// assembled with `concat!` so the assertion cannot match ITSELF.
// pin: plan and execute both check the built-in MCP receipt —
// both phases spawn copilot, and no test here runs the vendor binary.
#[test]
fn the_receipt_guard_is_wired_into_both_phases() {
    let code = code_of(include_str!("lib.rs"));
    for phase in ["fnplan(", "fnexecute("] {
        assert!(
            fn_body(&code, phase).contains(concat!("self.check_builtin_mcps(", "&r.stdout,")),
            "D7's guard must be called on the {phase} path"
        );
    }
}

/// The D9 seam itself, not just its source-text pin: replacing
/// `check_skills_loaded`'s body with `Ok(())` must RED something. Mirrors the
/// D7 seam test above — a pin alone counts substrings and cannot see a gutted
/// body. Also proves D9 carries NO escape hatch: the D7 hatch must not
/// suppress a missing skill.
#[test]
fn check_skills_loaded_fails_a_run_missing_a_ralphy_skill() {
    let required = vec!["reviewer".to_owned(), "staged-plan".to_owned()];
    let missing = concat!(
        r#"{"type":"session.skills_loaded","data":{"skills":[{"name":"reviewer"}]},"#,
        r#""ephemeral":true}"#,
        "\n"
    );
    let agent = CopilotAgent::new(None, PathBuf::from("/run"));
    let err = agent
        .check_skills_loaded(missing, &required)
        .expect_err("a missing ralphy skill must fail the run");
    assert!(err.to_string().contains("staged-plan"), "{err}");

    // The D7 hatch is scoped to D7: it must NOT suppress the capability guard.
    let permissive = CopilotAgent::new(None, PathBuf::from("/run")).with_allow_builtin_mcps(true);
    assert!(
        permissive.check_skills_loaded(missing, &required).is_err(),
        "D9 has no escape hatch; the D7 hatch must not suppress it"
    );

    // A receipt listing both passes through the seam.
    let complete = concat!(
        r#"{"type":"session.skills_loaded","data":{"skills":[{"name":"reviewer"},"#,
        r#"{"name":"staged-plan"}]},"ephemeral":true}"#,
        "\n"
    );
    assert!(agent.check_skills_loaded(complete, &required).is_ok());
}

/// Same reasoning as D7's pin, for D9: no test here constructs a `Workspace`,
/// so deleting either call site would leave the suite green and ADR-0041 D9 a
/// silent no-op. Pins both the materialization and the receipt assertion.
// pin: plan and execute both materialize, list and check the skills —
// both phases spawn copilot, and no test here runs the vendor binary.
#[test]
fn the_skills_guard_is_wired_into_both_phases() {
    let code = code_of(include_str!("lib.rs"));
    for phase in ["fnplan(", "fnexecute("] {
        let body = fn_body(&code, phase);
        assert!(
            body.contains(concat!("self.check_skills_loaded(", "&r.stdout,")),
            "D9's guard must be called on the {phase} path"
        );
        assert!(
            body.contains(concat!("materialize_copilot", "_skills(ws)")),
            "skills must be materialized on the {phase} path"
        );
        assert!(
            body.contains(concat!("self.check_skills_listed(", "ws.repo_root(),")),
            "the skill listing must be checked on the {phase} path"
        );
    }
}

fn argv(cmd: &std::process::Command) -> Vec<String> {
    cmd.get_args()
        .map(|a| a.to_string_lossy().into_owned())
        .collect()
}

/// The body of the method whose signature starts with `sig`, with all
/// whitespace removed: from the signature to the first line that is only the
/// method's closing brace at impl indentation (rustfmt layout).
fn method_body(src: &str, sig: &str) -> String {
    let start = src
        .find(sig)
        .unwrap_or_else(|| panic!("`{sig}` is not in the source"));
    let mut body = String::new();
    for line in src.split_at(start).1.split_inclusive('\n') {
        body.push_str(line);
        if line.trim_end() == "    }" {
            break;
        }
    }
    body.split_whitespace().collect()
}

/// The argv tests below prove `phase_model`/`phase_effort` and the builder.
/// This pins that each phase asks for its own model and effort, so `plan`
/// cannot run with the execute pins or the reverse.
// pin: plan and execute each read the model and effort of their own phase —
// both phases spawn copilot, and no test here runs the vendor binary.
#[test]
fn each_phase_reads_its_own_model_and_effort() {
    let src = production_text(include_str!("lib.rs"));
    let plan = method_body(src, "fn plan(");
    let execute = method_body(src, "fn execute(");
    for (name, body, own, other) in [
        ("plan", &plan, "Phase::Plan", "Phase::Execute"),
        ("execute", &execute, "Phase::Execute", "Phase::Plan"),
    ] {
        for call in ["self.phase_model(", "self.phase_effort("] {
            let expected = format!("{call}{own})");
            assert!(body.contains(&expected), "`{name}` must call `{expected}`");
        }
        assert!(!body.contains(other), "`{name}` must not read `{other}`");
    }
}

#[test]
fn the_builder_puts_the_given_model_in_argv() {
    let agent = CopilotAgent::new(Some("exec-pin".into()), PathBuf::from("/run"))
        .with_plan_model(Some("plan-pin".into()));
    let cmd = build_copilot_command(
        "s1",
        ModelChoice {
            model: agent.phase_model(Phase::Plan),
            effort: None,
        },
        Path::new("/repo"),
        false,
        &[],
    );
    let args = argv(&cmd);
    let i = args.iter().position(|a| a == "--model").unwrap();
    assert_eq!(args[i + 1], "plan-pin");
}

#[test]
fn phase_model_gives_the_exec_pin_to_the_builder() {
    let agent = CopilotAgent::new(Some("exec-pin".into()), PathBuf::from("/run"))
        .with_plan_model(Some("plan-pin".into()));
    let cmd = build_copilot_command(
        "s1",
        ModelChoice {
            model: agent.phase_model(Phase::Execute),
            effort: None,
        },
        Path::new("/repo"),
        false,
        &[],
    );
    let args = argv(&cmd);
    let i = args.iter().position(|a| a == "--model").unwrap();
    assert_eq!(args[i + 1], "exec-pin");
}

#[test]
fn the_builder_omits_model_when_unpinned() {
    let agent = CopilotAgent::new(None, PathBuf::from("/run"));
    for phase in [Phase::Plan, Phase::Execute] {
        let cmd = build_copilot_command(
            "s1",
            ModelChoice {
                model: agent.phase_model(phase),
                effort: None,
            },
            Path::new("/repo"),
            false,
            &[],
        );
        let args = argv(&cmd);
        assert!(!args.iter().any(|a| a == "--model"), "argv: {args:?}");
    }
}

fn fixture_catalog() -> CopilotCatalog {
    parse_catalog(
        include_str!("../fixtures/capi-models-2026-07-20.log"),
        "probe-1",
    )
    .expect("the fixture parses")
}

/// The end-to-end shape of D5a on the plan phase: an `xhigh` request against a
/// model that publishes only `low/medium/high` rides the argv as `high`.
#[test]
fn the_builder_carries_the_clamped_effort_in_argv() {
    let agent = CopilotAgent::new(None, PathBuf::from("/run"))
        .with_plan_model(Some("gpt-5-mini".into()))
        .with_plan_effort(Some("xhigh".into()));
    let cat = fixture_catalog();
    let model = agent.phase_model(Phase::Plan);
    let effort = agent
        .phase_effort(Phase::Plan)
        .and_then(|e| effort::resolve_effort(Some(e), model, Some(&cat)));
    let cmd = build_copilot_command(
        "s1",
        ModelChoice {
            model,
            effort: effort.as_deref(),
        },
        Path::new("/repo"),
        false,
        &[],
    );
    let args = argv(&cmd);
    let i = args
        .iter()
        .position(|a| a == "--effort")
        .unwrap_or_else(|| panic!("--effort missing: {args:?}"));
    assert_eq!(args[i + 1], "high");
}

/// The default run: no effort requested, no `--effort` token, and the catalog
/// is never consulted (`phase_effort` short-circuits before `and_then`).
#[test]
fn the_builder_omits_effort_when_unset() {
    let agent = CopilotAgent::new(None, PathBuf::from("/run"));
    for phase in [Phase::Plan, Phase::Execute] {
        let effort = agent
            .phase_effort(phase)
            .and_then(|e| effort::resolve_effort(Some(e), None, None));
        assert_eq!(effort, None);
        let cmd = build_copilot_command(
            "s1",
            ModelChoice {
                model: agent.phase_model(phase),
                effort: effort.as_deref(),
            },
            Path::new("/repo"),
            false,
            &[],
        );
        let args = argv(&cmd);
        assert!(!args.iter().any(|a| a == "--effort"), "argv: {args:?}");
    }
}

/// A default run must not touch the vendor's session store for effort: the
/// reader COPIES the whole database, and `effort_mismatch`'s own `?` cannot
/// prevent it — Rust evaluates arguments before the call. The counter is what
/// makes "reads nothing" observable; without it the eager form passes too.
#[test]
fn no_effort_requested_reads_no_session_store() {
    use std::cell::Cell;
    let reads = Cell::new(0);
    warn_effort_mismatch_with(None, "s1", || {
        reads.set(reads.get() + 1);
        Some("high".into())
    });
    assert_eq!(reads.get(), 0, "a default run must read no store");

    warn_effort_mismatch_with(Some("high"), "s1", || {
        reads.set(reads.get() + 1);
        Some("medium".into())
    });
    assert_eq!(reads.get(), 1, "a requested effort IS verified post-hoc");
}

/// The model catalog, the effort table and the settings slice read the
/// vendor's live catalog; none of them carries a model table of its own.
// pin: the catalog, effort and settings code carry no model id of their own —
// a table that agrees with the live catalog looks the same to every behavior test.
#[test]
fn no_hardcoded_model_table() {
    for (file, src) in [
        ("catalog.rs", include_str!("catalog.rs")),
        ("effort.rs", include_str!("effort.rs")),
        ("settings.rs", include_str!("settings.rs")),
    ] {
        let production = production_text(src);
        for needle in [
            concat!("\"", "claude-"),
            concat!("\"", "gpt-5"),
            concat!("\"", "gemini-"),
            concat!("\"", "kimi-"),
        ] {
            assert!(
                !production.contains(needle),
                "{file}: hardcoded model id {needle} in production code"
            );
        }
    }
}

/// The per-issue setter reaches the budget, and the run deadline clamps it.
#[test]
fn budget_setters_reach_the_issue_deadline() {
    let run_deadline = Instant::now() + Duration::from_secs(1);
    let agent = CopilotAgent::new(None, std::path::PathBuf::from("/run"))
        .with_max_minutes_per_issue(120)
        .with_run_deadline(Some(run_deadline));
    assert_eq!(agent.budget.max_minutes_per_issue, 120);
    assert_eq!(
        agent.budget.deadline(ralphy_core::UNBOUNDED_ISSUE_HORIZON),
        run_deadline
    );
}
