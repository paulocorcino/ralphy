//! The arguments of `ralphy run`.

use std::path::PathBuf;

use clap::Args;
use ralphy_core::Effort;

use super::{AgentParser, CliAgent, CliBranchMode};

#[derive(Args)]
#[expect(
    clippy::struct_excessive_bools,
    reason = "each bool is one independent flag of `ralphy run`, not a state"
)]
pub(crate) struct RunArgs {
    /// Any folder inside the repo.
    #[arg(long, default_value = ".")]
    pub(crate) repo: PathBuf,

    /// The agent that does the work. `claude` (the default) runs in a live
    /// terminal session; the other agents run without one. Use `--plan-agent`
    /// to plan with a different agent.
    #[arg(long = "agent", value_parser = AgentParser::<CliAgent>::new(), default_value = "claude")]
    pub(crate) agent: CliAgent,

    /// The agent that writes the plan. Without it, `--agent` also plans. For
    /// example, `--agent opencode --plan-agent claude` means Claude plans and
    /// `OpenCode` does the work. Any two agents can be paired.
    // ADR-0009.
    #[arg(long = "plan-agent", value_parser = AgentParser::<CliAgent>::new())]
    pub(crate) plan_agent: Option<CliAgent>,

    /// Work only this issue. Without it, the whole queue is worked.
    #[arg(long)]
    pub(crate) only_issue: Option<u64>,

    /// Work exactly these issues, in this order, whatever their queue labels:
    /// `--issues 5,3,9`. Dependencies do not change the order. As with
    /// `--only-issue`, a `stop-before` label is ignored. Unlike `--only-issue`,
    /// an issue with a label that returns it to a person is skipped. Cannot be
    /// used with `--only-issue`.
    // ADR-0016.
    #[arg(long, value_delimiter = ',', conflicts_with = "only_issue")]
    pub(crate) issues: Vec<u64>,

    /// A label that puts an open issue in the queue (repeat for more). Default:
    /// `ready-for-agent` and `AFK`, plus any label mapped to `ready-for-agent`
    /// in docs/agents/triage-labels.md.
    #[arg(long = "queue-label")]
    pub(crate) queue_label: Vec<String>,

    /// Start no new issue after this many hours. Default: no limit.
    #[arg(long)]
    pub(crate) deadline_hours: Option<f64>,

    /// Only write the plans: change no files, and delete the empty run branch.
    #[arg(long)]
    pub(crate) dry_run: bool,

    /// Print plain log lines instead of the animated display (setting
    /// `RUST_LOG` or `RALPHY_LOG` does the same). Useful for debugging or CI.
    #[arg(long)]
    pub(crate) verbose: bool,

    /// The branch or commit that the run branch starts from. Only used with
    /// `--branch-mode new`. Default: origin/main, or `base_branch` in
    /// settings.json.
    #[arg(long)]
    pub(crate) base_branch: Option<String>,

    /// Where the commits go: `new` makes a new `afk/run-*` branch from
    /// `--base-branch`; `current` commits on the branch you are on, and ignores
    /// `--base-branch`. Default: new, or `branch_mode` in settings.json.
    #[arg(long = "branch-mode", value_enum)]
    pub(crate) branch_mode: Option<CliBranchMode>,

    /// The model that writes the plan. Default: opus, or `claude.plan_model` in
    /// settings.json. For Copilot the setting is `copilot.plan_model`; when it
    /// is not set, Copilot chooses its own model.
    #[arg(long)]
    pub(crate) plan_model: Option<String>,

    /// Reasoning effort for the plan. When unset, Ralphy uses the
    /// `plan_effort` of the agent in settings.json, then `claude.plan_effort`.
    /// No effect on Cursor, Kimi and `OpenCode`. Antigravity uses it only with
    /// a model id that has no effort in its name.
    #[arg(long)]
    pub(crate) plan_effort: Option<Effort>,

    /// Use this model for the work on every issue, instead of the model the
    /// plan chooses. For Copilot the setting is `copilot.exec_model`; when it
    /// is not set, Copilot chooses its own model.
    #[arg(long)]
    pub(crate) exec_model: Option<String>,

    /// `OpenCode` only: a `--variant` value, passed to `opencode run` as it is.
    /// `--plan-effort` and `--exec-effort` have no effect on `OpenCode`. When
    /// unset, Ralphy sends no variant.
    // ADR-0005 D3 amendment, ADR-0044 D8.
    #[arg(long)]
    pub(crate) exec_variant: Option<String>,

    /// Reasoning effort for the work. When unset, Ralphy uses the
    /// `exec_effort` of the agent in settings.json, then `claude.exec_effort`.
    /// No effect on Cursor, Kimi and `OpenCode`. Antigravity uses it only with
    /// a model id that has no effort in its name.
    #[arg(long)]
    pub(crate) exec_effort: Option<Effort>,

    /// The model for the work when the plan does not choose one. Default:
    /// sonnet, or `claude.default_exec_model` in settings.json.
    #[arg(long)]
    pub(crate) default_exec_model: Option<String>,

    /// Stop the work on an issue after this many minutes. Default: no limit, or
    /// `claude.max_minutes_per_issue` in settings.json. Without a limit, only
    /// `--deadline-hours` and `--idle-minutes` stop an issue.
    #[arg(long)]
    pub(crate) max_minutes_per_issue: Option<u64>,

    /// Stop an agent that shows no progress for this many minutes, for example
    /// one that is stuck or that retries without saying so. Default: 20 without
    /// a terminal session, 45 with one, or `idle_minutes` in settings.json. `0`
    /// turns this off.
    #[arg(long)]
    pub(crate) idle_minutes: Option<u64>,

    /// Turn on Claude's Remote Control, so you can follow the work and step in
    /// from the mobile app.
    #[arg(long, overrides_with = "no_remote_control")]
    pub(crate) remote_control: bool,

    /// Turn off Remote Control for this run.
    #[arg(long = "no-remote-control", overrides_with = "remote_control")]
    pub(crate) no_remote_control: bool,

    /// Run Claude as a series of `claude -p` calls instead of a terminal
    /// session. For machines with no terminal, such as CI.
    #[arg(long)]
    pub(crate) headless_exec: bool,

    /// With `--headless-exec`: the most `claude -p` calls for one issue before
    /// Ralphy marks it as stuck.
    #[arg(long, default_value_t = 6)]
    pub(crate) max_exec_calls: u32,

    /// When the agent reaches a usage limit, stop and show when the limit
    /// resets. Without this flag, Ralphy waits for the reset and then continues
    /// the same issue.
    // ADR-0003.
    #[arg(long)]
    pub(crate) stop_on_limit: bool,

    /// Send no Telegram messages for this run, even when Telegram is set up.
    // ADR-0007.
    #[arg(long)]
    pub(crate) no_telegram: bool,

    /// The title of the Telegram message for this run, instead of the automatic
    /// one.
    #[arg(long)]
    pub(crate) title: Option<String>,

    /// Do nothing (exit 0) when another run is already working in the repo.
    /// Scheduled runs use this, so a timer never starts a second run. Without
    /// it, Ralphy only warns.
    #[arg(long)]
    pub(crate) if_idle: bool,

    /// Work only the issues assigned to this GitHub login (`@me` is you).
    /// Overrides `queue.assignee` in the settings. `--only-issue` and
    /// `--issues` ignore it.
    #[arg(long)]
    pub(crate) assignee: Option<String>,

    /// Ignore the `queue.assignee` setting for this run. Cannot be used with
    /// `--assignee`.
    #[arg(long = "no-assignee", conflicts_with = "assignee")]
    pub(crate) no_assignee: bool,
}
