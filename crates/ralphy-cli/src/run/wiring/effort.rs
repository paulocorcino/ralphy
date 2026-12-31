//! The effort of a run, resolved for each phase (ADR-0044).

use anyhow::Result;
use ralphy_agent_claude::ClaudeSettings;
use ralphy_core::Effort;

use crate::cli::RunArgs;
use crate::config;

/// Vendor-neutral effort resolved independently for planning and execution.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) struct ResolvedEffort {
    pub(crate) plan: Option<Effort>,
    pub(crate) exec: Option<Effort>,
}

impl ResolvedEffort {
    /// Each phase from its own flag, then its own `claude.*_effort`.
    pub(crate) fn from_run(args: &RunArgs, claude: &ClaudeSettings) -> Result<Self> {
        Ok(Self {
            plan: config::resolve_effort(args.plan_effort, claude.plan_effort.clone(), None)?,
            exec: config::resolve_effort(args.exec_effort, claude.exec_effort.clone(), None)?,
        })
    }
}

/// Translate resolved Effort into the string form adapters store on
/// `with_plan_effort` / `with_exec_effort`. Vendor-neutral (ADR-0044 D5): every
/// adapter receives the word so a documented discard site is real, not "never
/// received".
pub(super) fn effort_strings(effort: ResolvedEffort) -> (Option<String>, Option<String>) {
    (
        effort.plan.map(|value| value.to_string()),
        effort.exec.map(|value| value.to_string()),
    )
}

#[cfg(test)]
mod tests {
    use super::super::tests::run_args;
    use super::*;

    fn claude(plan: &str, exec: &str) -> ClaudeSettings {
        ClaudeSettings {
            plan_effort: Some(plan.to_owned()),
            exec_effort: Some(exec.to_owned()),
            ..Default::default()
        }
    }

    #[test]
    fn each_phase_reads_its_own_flag_and_its_own_setting() {
        let saved = claude("low", "medium");
        let words = |flags: &[&str]| {
            effort_strings(ResolvedEffort::from_run(&run_args(flags), &saved).unwrap())
        };
        let pair = |plan: &str, exec: &str| (Some(plan.to_owned()), Some(exec.to_owned()));

        assert_eq!(words(&[]), pair("low", "medium"));
        assert_eq!(words(&["--plan-effort", "high"]), pair("high", "medium"));
        assert_eq!(words(&["--exec-effort", "max"]), pair("low", "max"));
    }
}
