//! One-shot headless Grok Build sessions for the `init` and `triage` flows
//! (ADR-0012 stages 2 and 8, ADR-0017): repo diagnosis, issue drafts, triage
//! and knowledge consolidation. None of them publishes to GitHub. Each one goes
//! through the same start as a run: the owned home, the guard and its proof.

use std::path::Path;
use std::process::Command;
use std::time::Duration;

use anyhow::{Context, Result};
use tracing::info;

use ralphy_adapter_support::{run_init_session, run_text_session, JsonSession, TextSession};
use ralphy_core::{
    build_diagnose_prompt, build_init_issues_prompt, build_triage_prompt, DiagnosisReport,
    DraftRequest, IssuesDraft, Settings, TriageDraft, TriageRequest, Usage, Workspace,
    PROMPT_CONSOLIDATE,
};

use crate::auth::{is_auth_error, GROK_AUTH_ERROR_MSG};
use crate::command::Install;
use crate::settings::GrokSettings;
use crate::start::{start, Setup, Start};
use crate::SPAWN_ERR;

/// The model and the effort the operator asked for.
#[derive(Debug, Clone, Copy)]
struct Choice<'a> {
    model: Option<&'a str>,
    effort: Option<&'a str>,
}

/// The call of a one-shot in `work_dir`, ready for its prompt. `repo` holds the
/// operator's settings; the guard's folder and the proof's log go in `files_dir`.
fn one_shot(work_dir: &Path, repo: &Path, files_dir: &Path, choice: Choice<'_>) -> Result<Command> {
    std::fs::create_dir_all(files_dir)
        .with_context(|| format!("creating {}", files_dir.display()))?;
    let install = Install::of_this_computer()?;
    let setup = Setup {
        install: &install,
        work_dir,
        files_dir,
        model: choice.model,
        effort: choice.effort,
        waiver: guard_waiver(repo),
    };
    match start(setup)? {
        Start::Ready(started) => Ok(started.cmd),
        Start::Refused(run) if is_auth_error(&run.log) => anyhow::bail!(GROK_AUTH_ERROR_MSG),
        Start::Refused(run) => anyhow::bail!(
            "could not start Grok Build: {}",
            crate::outcome::vendor_error(&run.log).unwrap_or("no reason given")
        ),
    }
}

/// The waiver of the guard's proof in `repo`. Settings that cannot be read do
/// not waive it.
fn guard_waiver(repo: &Path) -> bool {
    Settings::load(&Workspace::new(repo))
        .unwrap_or_default()
        .agent_settings::<GrokSettings>(GrokSettings::SECTION)
        .unwrap_or_default()
        .run_without_guard_proof_i_understand_the_risk
}

/// Run a one-shot headless Grok Build repo-diagnosis session (ADR-0012 stage 2)
/// from `neutral_cwd` — a directory OUTSIDE the target repo. The target `repo` is
/// passed as data in the prompt; the session writes its JSON report to
/// `<neutral_cwd>/diagnosis.json`, which this function reads, validates against
/// [`DiagnosisReport`], and returns.
pub fn diagnose_repo(
    repo: &Path,
    neutral_cwd: &Path,
    model: Option<&str>,
    effort: Option<&str>,
    timeout: Duration,
) -> Result<DiagnosisReport> {
    let out_path = neutral_cwd.join("diagnosis.json");
    let prompt = build_diagnose_prompt(repo, &out_path);
    let log_path = neutral_cwd.join("diagnose.log");

    info!(?model, "diagnosing repo with grok");
    let cmd = one_shot(neutral_cwd, repo, neutral_cwd, Choice { model, effort })?;
    run_init_session(
        JsonSession {
            cmd,
            prompt: &prompt,
            timeout,
            log_path: &log_path,
            out_path: &out_path,
            spawn_err: SPAWN_ERR,
            auth_msg: GROK_AUTH_ERROR_MSG,
            timeout_msg: "diagnosis session hit the wall timeout",
            missing_msg: "diagnosis session left no report",
        },
        is_auth_error,
        |raw| {
            serde_json::from_str(raw).with_context(|| {
                format!(
                    "diagnosis report at {} did not match the schema",
                    out_path.display()
                )
            })
        },
    )
}

/// Run a one-shot headless Grok Build backlog/milestone → issues session
/// (ADR-0012 stage 8). Unlike [`diagnose_repo`] this runs IN the repo cwd — it
/// needs the repo's domain glossary/ADRs and (on the milestone path) writes a PRD
/// under `docs/prd/`. The session writes its [`IssuesDraft`] JSON to `out_path`,
/// which this function reads, validates against the schema, and returns. It NEVER
/// publishes to GitHub — that is the cli's job after the dev confirms.
#[expect(
    clippy::too_many_arguments,
    reason = "public entry point called by the composition root with one value per setting"
)]
pub fn draft_issues(
    repo: &Path,
    out_path: &Path,
    req: &DraftRequest<'_>,
    model: Option<&str>,
    effort: Option<&str>,
    timeout: Duration,
) -> Result<IssuesDraft> {
    let prompt =
        build_init_issues_prompt(repo, req.mode, req.source_docs, req.triage_label, out_path);
    let log_path = repo.join(".ralphy").join("init-issues.log");

    info!(
        ?model,
        mode = req.mode.as_str(),
        "drafting issues with grok"
    );
    let cmd = one_shot(repo, repo, &repo.join(".ralphy"), Choice { model, effort })?;
    run_init_session(
        JsonSession {
            cmd,
            prompt: &prompt,
            timeout,
            log_path: &log_path,
            out_path,
            spawn_err: SPAWN_ERR,
            auth_msg: GROK_AUTH_ERROR_MSG,
            timeout_msg: "backlog → issues session hit the wall timeout",
            missing_msg: "issues session left no draft",
        },
        is_auth_error,
        |raw| {
            serde_json::from_str(raw).with_context(|| {
                format!(
                    "issues draft at {} did not match the schema",
                    out_path.display()
                )
            })
        },
    )
}

/// Run a one-shot headless Grok Build agent-triage session (ADR-0017). Mirrors
/// [`draft_issues`] but drives the triage charter over each `triage-agent` issue's
/// body + full comment thread, writing a [`TriageDraft`] JSON to `out_path` for the
/// cli to apply after the operator confirms. Never publishes to GitHub.
/// The attachment list names each image, which Grok Build reads by its path.
#[expect(
    clippy::too_many_arguments,
    reason = "public entry point called by the composition root with one value per setting"
)]
pub fn triage_issues(
    repo: &Path,
    out_path: &Path,
    req: &TriageRequest<'_>,
    model: Option<&str>,
    effort: Option<&str>,
    timeout: Duration,
) -> Result<TriageDraft> {
    let prompt = format!(
        "{}{}{}",
        build_triage_prompt(repo, req.issue_numbers, req.queue_label, out_path),
        req.thread_block,
        req.attachments_manifest
    );
    let log_path = repo.join(".ralphy").join("triage.log");

    info!(?model, "triaging issues with grok");
    let cmd = one_shot(repo, repo, &repo.join(".ralphy"), Choice { model, effort })?;
    run_init_session(
        JsonSession {
            cmd,
            prompt: &prompt,
            timeout,
            log_path: &log_path,
            out_path,
            spawn_err: SPAWN_ERR,
            auth_msg: GROK_AUTH_ERROR_MSG,
            timeout_msg: "triage session hit the wall timeout",
            missing_msg: "triage session left no draft",
        },
        is_auth_error,
        |raw| {
            serde_json::from_str(raw).with_context(|| {
                format!(
                    "triage draft at {} did not match the schema",
                    out_path.display()
                )
            })
        },
    )
}

/// Run a one-shot headless Grok Build knowledge-consolidation session in `ws`'s
/// repo cwd: pipe the shared consolidation charter on stdin and wait up to
/// `timeout`. The session's only deliverable is the rewritten `KNOWLEDGE.md`, which
/// the caller verifies; the consumed notes are archived by the caller, not here.
///
/// Returns the tokens of the call, so the run's total counts them (issue #269).
pub fn consolidate_knowledge(
    ws: &Workspace,
    run_dir: &Path,
    model: Option<&str>,
    effort: Option<&str>,
    timeout: Duration,
) -> Result<Usage> {
    std::fs::create_dir_all(run_dir).context("creating the run directory")?;
    let log_path = run_dir.join("consolidate.log");

    info!(?model, "consolidating knowledge with grok");
    let cmd = one_shot(
        ws.repo_root(),
        ws.repo_root(),
        run_dir,
        Choice { model, effort },
    )?;
    let log = run_text_session(
        TextSession {
            cmd,
            prompt: PROMPT_CONSOLIDATE,
            timeout,
            log_path: &log_path,
            spawn_err: SPAWN_ERR,
            auth_msg: GROK_AUTH_ERROR_MSG,
            timeout_msg: "consolidation session hit the wall timeout",
        },
        is_auth_error,
    )?;
    Ok(crate::usage::parse_usage(&log, model))
}
