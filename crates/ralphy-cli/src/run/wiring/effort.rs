//! The effort of a run (ADR-0044): what the operator set, kept apart until the
//! agent of a phase is known.

use anyhow::Result;
use ralphy_agent_claude::ClaudeSettings;
use ralphy_core::Effort;

use crate::cli::RunArgs;
use crate::config;

/// The effort sources that every agent of the run shares, for each phase.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) struct RunEffort {
    plan: PhaseEffort,
    exec: PhaseEffort,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
struct PhaseEffort {
    flag: Option<Effort>,
    /// The persisted `claude.*_effort`, the fallback of every agent.
    shared: Option<Effort>,
}

impl RunEffort {
    /// Read both phases. A wrong `claude.*_effort` fails here, before the run
    /// starts, whichever agent runs; a flag for the same phase replaces it.
    pub(crate) fn from_run(args: &RunArgs, claude: &ClaudeSettings) -> Result<Self> {
        let phase = |flag: Option<Effort>, key, saved: Option<&str>| -> Result<PhaseEffort> {
            let shared = match flag {
                Some(_) => None,
                None => config::parse_shared_effort(key, saved)?,
            };
            Ok(PhaseEffort { flag, shared })
        };
        let (plan, exec) = (claude.plan_effort.as_deref(), claude.exec_effort.as_deref());
        Ok(Self {
            plan: phase(args.plan_effort, "claude.plan_effort", plan)?,
            exec: phase(args.exec_effort, "claude.exec_effort", exec)?,
        })
    }

    /// The plan and execute words of an agent with these own keys.
    pub(super) fn for_agent(
        self,
        own_plan: Option<&str>,
        own_exec: Option<&str>,
    ) -> (Option<String>, Option<String>) {
        let word = |phase: PhaseEffort, own| config::resolve_effort(phase.flag, own, phase.shared);
        (word(self.plan, own_plan), word(self.exec, own_exec))
    }

    /// The words of an agent that has no effort key of its own.
    pub(super) fn without_own_key(self) -> (Option<String>, Option<String>) {
        self.for_agent(None, None)
    }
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
            RunEffort::from_run(&run_args(flags), &saved)
                .unwrap()
                .without_own_key()
        };
        let pair = |plan: &str, exec: &str| (Some(plan.to_owned()), Some(exec.to_owned()));

        assert_eq!(words(&[]), pair("low", "medium"));
        assert_eq!(words(&["--plan-effort", "high"]), pair("high", "medium"));
        assert_eq!(words(&["--exec-effort", "max"]), pair("low", "max"));
    }
    /// A wrong `claude.*_effort` stops the run, also for an agent with its own
    /// key; the flag of that phase replaces it.
    #[test]
    fn a_wrong_shared_effort_stops_the_run_unless_its_flag_is_given() {
        let saved = claude("low", "extreme");
        let read = |flags: &[&str]| RunEffort::from_run(&run_args(flags), &saved);
        assert!(read(&["--agent", "copilot"]).is_err());
        assert!(read(&["--plan-effort", "high"]).is_err());
        assert!(read(&["--exec-effort", "high"]).is_ok());
    }
}
