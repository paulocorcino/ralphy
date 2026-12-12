//! The first-run setup state in `<store>/setup.toml`: pending or done, and
//! the outcome of each step (ADR-0102 D2, D7). Not a secret.

use std::path::{Path, PathBuf};

use anyhow::{Context, Result};
use serde::{Deserialize, Serialize};

/// Whether the first-run setup still waits for its owner.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum SetupStatus {
    Pending,
    Done,
}

/// One step of the first-run setup page.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Step {
    Name,
    Security,
    Project,
    Agent,
}

/// What the owner did with one step.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum StepOutcome {
    #[default]
    Open,
    Done,
    Skipped,
}

/// The outcome of every step, the `[steps]` table of `setup.toml`.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct Steps {
    #[serde(default)]
    pub name: StepOutcome,
    #[serde(default)]
    pub security: StepOutcome,
    #[serde(default)]
    pub project: StepOutcome,
    #[serde(default)]
    pub agent: StepOutcome,
}

impl Steps {
    fn slot(&mut self, step: Step) -> &mut StepOutcome {
        match step {
            Step::Name => &mut self.name,
            Step::Security => &mut self.security,
            Step::Project => &mut self.project,
            Step::Agent => &mut self.agent,
        }
    }
}

/// The first-run setup state of one daemon store.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub struct SetupState {
    pub status: SetupStatus,
    #[serde(default)]
    pub steps: Steps,
}

impl SetupState {
    /// A setup that waits for its owner, with every step open.
    pub fn pending() -> Self {
        Self {
            status: SetupStatus::Pending,
            steps: Steps::default(),
        }
    }

    pub fn is_done(&self) -> bool {
        self.status == SetupStatus::Done
    }

    /// Record `outcome` for `step`.
    pub(super) fn record(&mut self, step: Step, outcome: StepOutcome) {
        *self.steps.slot(step) = outcome;
    }
}

fn state_path(store: &Path) -> PathBuf {
    store.join("setup.toml")
}

/// The state in `setup.toml`, or `Ok(None)` when the store has no such file.
pub(super) fn load(store: &Path) -> Result<Option<SetupState>> {
    let path = state_path(store);
    match std::fs::read_to_string(&path) {
        Ok(text) => toml::from_str(&text)
            .map(Some)
            .with_context(|| format!("parsing {}", path.display())),
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => Ok(None),
        Err(e) => Err(e).with_context(|| format!("reading {}", path.display())),
    }
}

/// Write `state` to `setup.toml`, creating the store.
pub(super) fn save(store: &Path, state: SetupState) -> Result<()> {
    crate::owner_only::create_owner_only_dir(store)?;
    let text = toml::to_string_pretty(&state).context("serializing the setup state")?;
    crate::owner_only::write_owner_only(&state_path(store), text.as_bytes())
}
