use super::*;
use ralphy_adapter_support::HeadlessRun;
use std::path::PathBuf;
use std::sync::Mutex;

static ENV_LOCK: Mutex<()> = Mutex::new(());

fn clean_run() -> HeadlessRun {
    HeadlessRun {
        stdout: String::new(),
        log: String::new(),
        exited_cleanly: true,
        timed_out: false,
        idle_killed: false,
        stopped: false,
        exit_code: Some(0),
    }
}

fn rollout(model_tokens: u64) -> String {
    format!(
        "{{\"type\":\"event_msg\",\"payload\":{{\"type\":\"token_count\",\
             \"info\":{{\"total_token_usage\":{{\"input_tokens\":{model_tokens},\
             \"cached_input_tokens\":0,\"output_tokens\":0}}}}}}}}"
    )
}

fn serialized_ledger_model(usage: &ralphy_core::Usage) -> String {
    let record = ralphy_core::ledger::LedgerRecord {
        project: "owner/repo".into(),
        actor_email: "dev@example.com".into(),
        actor_name: "Dev".into(),
        ralphy_version: "test".into(),
        issue: 356,
        phase: "test".into(),
        agent: "codex".into(),
        model: usage.model.clone().unwrap_or_else(|| "unknown".into()),
        session_id: Some("session".into()),
        run_id: None,
        outcome: "done".into(),
        tokens: usage.clone(),
        ts: "2026-07-29T00:00:00Z".into(),
    };
    let value: serde_json::Value =
        serde_json::from_str(&ralphy_core::ledger::record_line(&record).unwrap()).unwrap();
    value["model"].as_str().unwrap().to_owned()
}

#[test]
fn plan_and_execute_agent_paths_serialize_the_resolved_model() {
    let _env = ENV_LOCK
        .lock()
        .unwrap_or_else(std::sync::PoisonError::into_inner);
    let restore = std::env::var_os("CODEX_HOME");
    let temp = tempfile::tempdir().unwrap();
    let repo = temp.path().join("repo");
    let codex_home = temp.path().join("codex");
    let sessions = codex_home.join("sessions");
    fs::create_dir_all(&repo).unwrap();
    fs::create_dir_all(&sessions).unwrap();
    std::env::set_var("CODEX_HOME", &codex_home);
    let ws = Workspace::new(&repo);
    let plan_path = ws.plan_path();
    let plan_rollout = sessions.join("rollout-plan.jsonl");
    let plan_agent = CodexAgent::new(Some("gpt-5-codex".into()), temp.path().join("plan-run"))
        .with_run_hook(move || {
            fs::write(
                &plan_path,
                "# Plan\n## Execution model: high\n## Steps\n- [ ] implement\n",
            )?;
            fs::write(&plan_rollout, rollout(10))?;
            Ok(clean_run())
        });
    let issue = Issue {
        number: 356,
        title: "model recovery".into(),
        body: String::new(),
        labels: Vec::new(),
        comments: Vec::new(),
    };

    let plan = Agent::plan(&plan_agent, &issue, &ws).unwrap();
    assert_eq!(plan.usage.model.as_deref(), Some("gpt-5-codex"));
    assert_eq!(serialized_ledger_model(&plan.usage), "gpt-5-codex");

    let execute_rollout = sessions.join("rollout-execute.jsonl");
    let out_path = ws.ralphy_dir().join("codex-last.txt");
    let execute_agent =
        CodexAgent::new(Some("gpt-5-codex".into()), temp.path().join("execute-run")).with_run_hook(
            move || {
                fs::write(&execute_rollout, rollout(20))?;
                fs::write(&out_path, "RALPHY_DONE_EXIT\n")?;
                Ok(clean_run())
            },
        );

    let execution = Agent::execute(&execute_agent, &plan, &ws).unwrap();
    assert_eq!(execution.usage.model.as_deref(), Some("gpt-5-codex"));
    assert_eq!(serialized_ledger_model(&execution.usage), "gpt-5-codex");

    match restore {
        Some(value) => std::env::set_var("CODEX_HOME", value),
        None => std::env::remove_var("CODEX_HOME"),
    }
}

/// The log shape that threw away a finished #356 execute: a repo grep echoed
/// this adapter's own `auth.rs` — [`CODEX_AUTH_ERROR_MSG`] and its literal
/// `401 Unauthorized` — into the child's combined stdout+stderr.
fn log_echoing_this_crates_auth_source() -> String {
    format!(
        "crates/ralphy-agent-codex/src\\auth.rs-6-pub(crate) const CODEX_AUTH_ERROR_MSG: &str =\n\
             crates/ralphy-agent-codex/src\\auth.rs-7-    \"{CODEX_AUTH_ERROR_MSG}\";\n"
    )
}

fn done_plan(ws: &Workspace) -> Plan {
    Plan {
        path: ws.plan_path(),
        open_steps: 1,
        recommended_model: Some("high".into()),
        usage: ralphy_core::Usage::default(),
        session_id: None,
    }
}

/// A green execution must survive the agent reading source that documents the
/// auth banner — and a genuinely failed one must still say `codex login`.
#[test]
fn a_clean_execute_outlives_its_own_auth_message_in_the_log() {
    let _env = ENV_LOCK
        .lock()
        .unwrap_or_else(std::sync::PoisonError::into_inner);
    let restore = std::env::var_os("CODEX_HOME");
    let temp = tempfile::tempdir().unwrap();
    let repo = temp.path().join("repo");
    let codex_home = temp.path().join("codex");
    fs::create_dir_all(&repo).unwrap();
    fs::create_dir_all(codex_home.join("sessions")).unwrap();
    std::env::set_var("CODEX_HOME", &codex_home);
    let ws = Workspace::new(&repo);
    let log = log_echoing_this_crates_auth_source();
    // The detector DOES fire on this text: what protects the run is the
    // failed-run gate in `run_exec_session`, not the needle.
    assert!(is_codex_auth_error(&log));

    let sentinel = ws.ralphy_dir().join("codex-last.txt");
    let clean_log = log.clone();
    let green = CodexAgent::new(Some("gpt-5-codex".into()), temp.path().join("green-run"))
        .with_run_hook(move || {
            fs::write(&sentinel, "RALPHY_DONE_EXIT\n")?;
            Ok(HeadlessRun {
                log: clean_log.clone(),
                ..clean_run()
            })
        });
    let execution = Agent::execute(&green, &done_plan(&ws), &ws)
        .expect("a clean run that merely read auth.rs is not an auth failure");
    assert_eq!(execution.outcome, ralphy_core::Outcome::Done);

    // Negative control: the same text from a run the CLI failed is the real
    // signal, and still bails with the actionable message.
    let signed_out = CodexAgent::new(
        Some("gpt-5-codex".into()),
        temp.path().join("signed-out-run"),
    )
    .with_run_hook(move || {
        Ok(HeadlessRun {
            log: log.clone(),
            exited_cleanly: false,
            exit_code: Some(1),
            ..clean_run()
        })
    });
    let err = Agent::execute(&signed_out, &done_plan(&ws), &ws).unwrap_err();
    assert!(err.to_string().contains(CODEX_AUTH_ERROR_MSG), "got: {err}");

    match restore {
        Some(value) => std::env::set_var("CODEX_HOME", value),
        None => std::env::remove_var("CODEX_HOME"),
    }
}

// ── effort → model_reasoning_effort ─────────────────────────────────────

#[test]
fn exec_effort_override_wins_over_the_tier_default() {
    // An explicit `--exec-effort high` beats the tier's routed default on
    // every issue — even when the tier (here `medium`→Terra:medium) would
    // otherwise route to `medium`.
    let agent = CodexAgent::new(None, PathBuf::from("/run")).with_exec_effort(Some("high".into()));
    assert_eq!(agent.resolved_exec_effort("medium"), "high");
    let cmd = build_codex_command(
        CODEX_MODEL_SOL,
        agent.resolved_exec_effort("medium"),
        Path::new("/repo"),
        Path::new("/repo/out.txt"),
        StatusHooks {
            exe: Path::new("/bin/ralphy"),
            file: Path::new("/run/agent-status.jsonl"),
        },
    );
    let args: Vec<String> = cmd
        .get_args()
        .map(|a| a.to_string_lossy().into_owned())
        .collect();
    assert!(
        args.iter().any(|a| a == "model_reasoning_effort=\"high\""),
        "argv must carry the operator's high effort: {args:?}"
    );
}

#[test]
fn unset_exec_effort_falls_back_to_the_tier_default() {
    // With no `--exec-effort`, the effort is whatever the tier routed — no
    // longer a flat `medium`. `xhigh`→Sol:high proves the high rung reaches
    // the argv unaided by an operator flag.
    let agent = CodexAgent::new(None, PathBuf::from("/run"));
    let (model, tier_effort) = tier_to_model_effort(Some("xhigh"));
    assert_eq!(agent.resolved_exec_effort(tier_effort), "high");
    let cmd = build_codex_command(
        model,
        agent.resolved_exec_effort(tier_effort),
        Path::new("/repo"),
        Path::new("/repo/out.txt"),
        StatusHooks {
            exe: Path::new("/bin/ralphy"),
            file: Path::new("/run/agent-status.jsonl"),
        },
    );
    let args: Vec<String> = cmd
        .get_args()
        .map(|a| a.to_string_lossy().into_owned())
        .collect();
    assert!(
        args.iter().any(|a| a == "model_reasoning_effort=\"high\""),
        "unset effort must inherit the tier's routed effort: {args:?}"
    );
}

// pin: plan and execute take their effort from the resolved effort helpers —
// both phases spawn codex, and no test here runs the vendor binary.
#[test]
fn plan_and_execute_use_the_resolved_effort_helpers() {
    // Pins the production call sites to the same helpers the argv tests drive —
    // a plan/execute that ignores stored fields would otherwise stay green.
    // Production text with whitespace removed, cut at the test module.
    let code: String = include_str!("lib.rs").split_whitespace().collect();
    let prod = code.split("#[cfg(test)]mod").next().unwrap_or_default();
    let body = |header: &str| -> &str {
        let start = prod
            .find(header)
            .unwrap_or_else(|| panic!("no {header:?} in lib.rs"));
        let open = start + prod.split_at(start).1.find('{').expect("a body");
        let mut depth = 0;
        let end = prod
            .split_at(open)
            .1
            .char_indices()
            .find_map(|(i, c)| {
                match c {
                    '{' => depth += 1,
                    '}' => depth -= 1,
                    _ => {}
                }
                (depth == 0).then_some(open + i)
            })
            .expect("a balanced body");
        prod.get(open..=end).expect("`}` is one byte")
    };
    assert!(
        body("fnplan(").contains("self.resolved_plan_effort()"),
        "plan must take its effort from resolved_plan_effort"
    );
    assert!(
        body("fnexecute(").contains("self.resolved_exec_effort(routed_effort)"),
        "execute must take its effort from resolved_exec_effort(routed_effort)"
    );
}

// ── resolve_model ───────────────────────────────────────────────────────

#[test]
fn resolve_model_override_wins() {
    // The explicit --exec-model override wins over config and the tier-routed
    // fallback, with no dependence on the machine's Codex config.
    let overridden = CodexAgent::new(Some("gpt-5".into()), PathBuf::from("/run"));
    assert_eq!(overridden.resolve_model(CODEX_MODEL_SOL), "gpt-5");
    assert_eq!(
        overridden.resolve_model(tier_to_model_effort(Some("low")).0),
        "gpt-5"
    );
}

#[test]
fn prompt_plan_codex_contains_reviewer_step() {
    assert!(
        PROMPT_PLAN_CODEX.contains("reviewer"),
        "planning prompt must reference the reviewer skill"
    );
    let lower = PROMPT_PLAN_CODEX.to_lowercase();
    assert!(
        lower.contains("only") && lower.contains("commits you made"),
        "reviewer step must scope to this issue's own commits"
    );
    assert!(
        !PROMPT_PLAN_CODEX.contains("independent subagent"),
        "must not use Claude 'independent subagent' phrasing"
    );
}

/// The per-issue setter reaches the budget, and the run deadline clamps it.
#[test]
fn budget_setters_reach_the_issue_deadline() {
    let run_deadline = Instant::now() + std::time::Duration::from_secs(1);
    let agent = CodexAgent::new(None, std::path::PathBuf::from("/run"))
        .with_max_minutes_per_issue(120)
        .with_run_deadline(Some(run_deadline));
    assert_eq!(agent.budget.max_minutes_per_issue, 120);
    assert_eq!(
        agent.budget.deadline(ralphy_core::UNBOUNDED_ISSUE_HORIZON),
        run_deadline
    );
}

/// Every session that builds a `codex exec` command writes the forge rule file
/// first (ADR-0072 D6): no test here runs a real session, so a call site that
/// lost `install_forge_rules` would leave the suite green.
// pin: every codex session installs the forge rules before it starts —
// a session spawns codex, and no test here runs the vendor binary.
#[test]
fn every_session_installs_the_forge_rules() {
    for (name, src) in [
        ("lib.rs", include_str!("lib.rs")),
        ("tasks.rs", include_str!("tasks.rs")),
    ] {
        let builds = src.matches("let cmd = build_codex_").count()
            + src.matches("self.watched_command(").count();
        let installs = src.matches("install_forge_rules(").count();
        assert!(builds > 0, "{name}: no session found");
        assert_eq!(
            installs, builds,
            "{name}: a session builds codex without the forge rules"
        );
    }
}
