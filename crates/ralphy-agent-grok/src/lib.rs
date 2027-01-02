//! The Grok Build adapter: drives headless `grok` behind the core [`Agent`]
//! contract. Everything that is Grok Build's own is confined here
//! (docs/adr/0114).
//!
//! `plan` and `execute` pipe the charter on stdin. Before each session Ralphy
//! proves that its guard runs in it (`proof`), and every call works in a home
//! that Ralphy owns (`home`), so the operator's own setup stays out of a run.

use std::fs;
use std::path::{Path, PathBuf};
use std::time::Instant;

use anyhow::{Context, Result};
use ralphy_adapter_support::{
    execute_charter, run_exec_session, run_plan_session, ExecCfg, HeadlessCall, HeadlessRun,
    IssueBudget, PlanCfg,
};
use ralphy_core::{git, plan, Agent, Execution, Issue, Outcome, Plan, PlanLimit, Workspace};
use tracing::info;

mod auth;
mod command;
mod guard_plugin;
mod home;
mod model;
mod outcome;
mod plan_usage;
mod proof;
mod settings;
mod start;
mod tasks;
mod usage;

pub use auth::{list_models, probe_grok_login, GrokLogin, GROK_AUTH_ERROR_MSG};
pub use model::price_key;
pub use outcome::is_usage_limit;
pub use plan_usage::{console_reset, read_quota};
pub use settings::GrokSettings;
pub use tasks::{consolidate_knowledge, diagnose_repo, draft_issues, triage_issues};

use command::Install;
use outcome::GrokFold;
use start::{Setup, Started};

/// Grok Build reads an image by its path in the prompt, in a folder outside the
/// project too (measured with 2.0.31 and `grok-4.7`).
pub const ACCEPTS_IMAGES: bool = true;

/// Why a write to a `String` is not handled.
const WRITE_TO_STRING: &str = "a write to a String does not fail";

/// What a call that did not start says.
const SPAWN_ERR: &str = "failed to start Grok Build (is it installed?)";

/// The planning prompt, made from `assets/prompts/plan/`.
const PROMPT_PLAN_GROK: &str = include_str!("../../../assets/prompts/prompt.plan.grok.md");

/// The model name of an event when the vendor chooses.
const DEFAULT_MODEL: &str = "default";

#[derive(Clone, Copy)]
enum Phase {
    Plan,
    Execute,
}

/// Drives Grok Build. A model or an effort of `None` is not sent, and the
/// vendor uses its own default.
#[derive(Debug)]
pub struct GrokAgent {
    plan_model: Option<String>,
    exec_model: Option<String>,
    plan_effort: Option<String>,
    exec_effort: Option<String>,
    settings: GrokSettings,
    /// Another program and home than the ones of this computer.
    install: Option<Install>,
    run_dir: PathBuf,
    budget: IssueBudget,
}

impl GrokAgent {
    pub fn new(model: Option<String>, run_dir: PathBuf) -> Self {
        Self {
            plan_model: None,
            exec_model: model,
            plan_effort: None,
            exec_effort: None,
            settings: GrokSettings::default(),
            install: None,
            run_dir,
            budget: IssueBudget::new(ralphy_core::DEFAULT_MAX_MINUTES_PER_ISSUE),
        }
    }

    /// Set the model used for `plan()`.
    #[must_use]
    pub fn with_plan_model(mut self, model: Option<String>) -> Self {
        self.plan_model = model;
        self
    }

    /// Set the effort of each phase, in Ralphy's words.
    #[must_use]
    pub fn with_efforts(mut self, plan: Option<String>, exec: Option<String>) -> Self {
        self.plan_effort = plan;
        self.exec_effort = exec;
        self
    }

    /// Set the operator's `grok` settings.
    #[must_use]
    pub fn with_settings(mut self, settings: GrokSettings) -> Self {
        self.settings = settings;
        self
    }

    /// Use this program and this home, for the tests of the adapter.
    #[must_use]
    pub fn with_install(mut self, program: PathBuf, home: PathBuf) -> Self {
        self.install = Some(Install { program, home });
        self
    }

    fn install(&self) -> Result<Install> {
        self.install
            .clone()
            .map_or_else(Install::of_this_computer, Ok)
    }

    /// Set the per-issue time limit in minutes.
    #[must_use]
    pub fn with_max_minutes_per_issue(mut self, minutes: u64) -> Self {
        self.budget = self.budget.with_max_minutes_per_issue(minutes);
        self
    }

    /// Stop a call after this many minutes with no output; `0` turns it off
    /// (docs/adr/0038).
    #[must_use]
    pub fn with_idle_minutes(mut self, minutes: u64) -> Self {
        self.budget = self.budget.with_idle_minutes(minutes);
        self
    }

    /// Set the run's own deadline (from `--deadline-hours`).
    #[must_use]
    pub fn with_run_deadline(mut self, run_deadline: Option<Instant>) -> Self {
        self.budget = self.budget.with_run_deadline(run_deadline);
        self
    }

    fn log_path(&self) -> PathBuf {
        self.run_dir.join("grok.log")
    }

    fn model(&self, phase: Phase) -> Option<&str> {
        match phase {
            Phase::Plan => self.plan_model.as_deref(),
            Phase::Execute => self.exec_model.as_deref(),
        }
    }

    fn setup<'a>(&'a self, phase: Phase, ws: &'a Workspace, install: &'a Install) -> Setup<'a> {
        let effort = match phase {
            Phase::Plan => self.plan_effort.as_deref(),
            Phase::Execute => self.exec_effort.as_deref(),
        };
        Setup {
            install,
            work_dir: ws.repo_root(),
            files_dir: &self.run_dir,
            model: self.model(phase),
            effort,
            waiver: self.settings.run_without_guard_proof_i_understand_the_risk,
        }
    }

    /// The reset of a plan that is used up, when the operator did not allow
    /// paid use; `None` when the phase may start.
    fn paid_usage_stop(&self, ws: &Workspace) -> Result<Option<plan_usage::UsedUp>> {
        if self.settings.allow_paid_usage {
            return Ok(None);
        }
        let used_up = plan_usage::used_up(&self.install()?, ws.repo_root());
        if used_up.is_some() {
            tracing::warn!(
                "the Grok Build plan is used up, so the queue stops here. To go on with paid \
                 use, run `ralphy config set grok.allow_paid_usage true`"
            );
        }
        Ok(used_up)
    }

    /// One phase: start the session, prove the guard, then give it `prompt`.
    /// `announce` tells the run that the work starts.
    fn call(
        &self,
        phase: Phase,
        ws: &Workspace,
        prompt: &str,
        announce: impl FnOnce(&str, &str),
    ) -> Result<(HeadlessRun, String)> {
        let install = self.install()?;
        let setup = self.setup(phase, ws, &install);
        let Started { cmd, session_id } = match start::start(setup)? {
            start::Start::Ready(started) => started,
            start::Start::Refused(run) => return Ok((run, String::new())),
        };
        announce(
            setup.model.unwrap_or(DEFAULT_MODEL),
            setup.effort.unwrap_or_default(),
        );
        // The time limit starts here, after the proof.
        let timeout = self.budget.timeout(ralphy_core::UNBOUNDED_ISSUE_HORIZON);
        let run = HeadlessCall::new(cmd, prompt, timeout, &self.log_path())
            .idle_minutes(self.budget.idle_minutes)
            .run()
            .context(SPAWN_ERR)?;
        Ok((run, session_id))
    }
}

/// When the limit that `log` tells of ends. `None` with no limit, or when the
/// vendor gives no time: it also refused an account with half a plan left.
fn reset_of_limit(log: &str, install: &Install, cwd: &Path) -> Option<ralphy_core::ResetAt> {
    outcome::limit_sentence(log)?;
    plan_usage::used_up(install, cwd)?.reset
}

impl Agent for GrokAgent {
    fn name(&self) -> &'static str {
        "grok"
    }

    fn plan(&self, issue: &Issue, ws: &Workspace) -> Result<Plan> {
        let install = self.install()?;
        ralphy_proc_util::grok::check_product(&install.program)?;
        let plan_path = ws.plan_path();
        let finalized = ralphy_adapter_support::plan_is_finalized_for(&plan_path, issue.number);
        if let Some(stop) = auth::resume_requires_login(finalized, || auth::login_of(&install)) {
            anyhow::bail!("{stop}");
        }
        let model = self.model(Phase::Plan);
        let run = || {
            if let Some(used_up) = self.paid_usage_stop(ws)? {
                let reset = used_up.reset;
                return Err(PlanLimit { reset }.into());
            }
            let charter = ralphy_adapter_support::PLAN_CHARTER;
            self.call(Phase::Plan, ws, charter, |model, effort| {
                ralphy_core::emit::planning("grok", model, effort, "");
            })
        };
        let session = run_plan_session(
            PlanCfg {
                issue_number: issue.number,
                ralphy_dir: &ws.ralphy_dir(),
                run_dir: &self.run_dir,
                plan_path: &plan_path,
                plan_charter_path: &ws.plan_charter_path(),
                charter_body: PROMPT_PLAN_GROK,
                log_path: &self.log_path(),
                auth_msg: GROK_AUTH_ERROR_MSG,
                no_plan_msg: "grok produced no plan",
            },
            run,
            auth::is_auth_error,
            |log| plan_stop(log, &install, ws.repo_root()),
        )?;

        // With no session, a finalized plan was used again and nothing ran.
        let plan_usage = session.as_ref().map_or_else(
            || usage::asked_model_usage(None, model),
            |(run, _)| usage::parse_usage(&run.stdout, model),
        );
        if let Some((run, session_id)) = &session {
            check_call(&outcome::fold_stream(&run.stdout), session_id)?;
        }
        let md = fs::read_to_string(&plan_path).context("reading the written plan.md")?;
        Ok(Plan {
            open_steps: plan::count_open_steps(&md),
            recommended_model: None,
            path: plan_path,
            usage: plan_usage,
            session_id: session.map(|(_, id)| id),
        })
    }

    fn execute(&self, _plan: &Plan, ws: &Workspace) -> Result<Execution> {
        let install = self.install()?;
        ralphy_proc_util::grok::check_product(&install.program)?;
        let model = self.model(Phase::Execute);
        if let Some(used_up) = self.paid_usage_stop(ws)? {
            return Ok(Execution {
                outcome: Outcome::Limit(used_up.reset),
                usage: usage::asked_model_usage(None, model),
                session_id: None,
            });
        }
        let before = git::head_sha(ws.repo_root()).unwrap_or_default();
        let (run, session_id) = run_exec_session(
            ExecCfg {
                ralphy_dir: &ws.ralphy_dir(),
                run_dir: &self.run_dir,
                log_path: &self.log_path(),
                auth_msg: GROK_AUTH_ERROR_MSG,
            },
            || {
                self.call(Phase::Execute, ws, &execute_charter(), |model, effort| {
                    ralphy_core::emit::executing("grok", 0, model, effort, "");
                })
            },
            auth::is_auth_error,
        )?;
        let after = git::head_sha(ws.repo_root()).unwrap_or_default();
        let fold = outcome::fold_stream(&run.stdout);
        if !fold.succeeded {
            if let Some(refusal) = model::refused_choice(&run.log) {
                return Err(refusal);
            }
        }
        check_call(&fold, &session_id)?;
        let committed = commit_range(&before, &after);
        if let Some(sentence) = outcome::limit_sentence(&run.log) {
            tracing::warn!("{}", outcome::limit_note(sentence, committed.as_deref()));
        }
        let reset = reset_of_limit(&run.log, &install, ws.repo_root());
        let outcome = outcome::classify(&fold, &run, committed.is_some(), reset);
        info!(
            ?outcome,
            exited_cleanly = run.exited_cleanly,
            timed_out = run.timed_out,
            exit_code = ?run.exit_code,
            committed = committed.is_some(),
            succeeded = fold.succeeded,
            "grok execution ended"
        );
        Ok(Execution {
            outcome,
            usage: usage::parse_usage(&run.stdout, model),
            session_id: Some(session_id).filter(|id| !id.is_empty()),
        })
    }
}

/// Why planning stopped with no plan. A refused model comes first: a wait, as
/// for a limit, does not heal it.
fn plan_stop(log: &str, install: &Install, cwd: &Path) -> Option<anyhow::Error> {
    model::refused_choice(log).or_else(|| {
        outcome::limit_sentence(log)?;
        let reset = reset_of_limit(log, install, cwd);
        Some(PlanLimit { reset }.into())
    })
}

/// The commits of a call as `abc1234..def5678`; `None` when HEAD did not move.
fn commit_range(before: &str, after: &str) -> Option<String> {
    let short = |sha: &str| sha.get(..7).unwrap_or(sha).to_owned();
    (before != after).then(|| format!("{}..{}", short(before), short(after)))
}

/// Check the session of a call, and name the commands that were refused in it:
/// the call ends well without them.
fn check_call(fold: &GrokFold, session_id: &str) -> Result<()> {
    match fold.session_id.as_deref() {
        Some(seen) if !session_id.is_empty() && seen != session_id => anyhow::bail!(
            "grok worked in another session: Ralphy asked for {session_id}, and it reported {seen}"
        ),
        _ => {}
    }
    for command in &fold.refused {
        tracing::warn!("grok: a command was refused: {command}");
    }
    Ok(())
}
