//! The removal of a container, a compose project or an image (ADR-0105 D10, D16):
//! first a plan of what goes, then the removal of what the operator confirmed.
//! No call here uses force, and none is a prune: a refusal of the engine is final.

use serde::{Deserialize, Serialize};

use crate::{Engine, EngineCause, EngineError, EngineKind, EngineText, FoundEngine};
use crate::{IsEnding, TunnelCommand};

mod blocked;
mod containers;
mod plan;
mod progress;
mod run;
mod seen;
mod steps;

pub use progress::RemovalProgress;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum ItemKind {
    Container,
    Network,
    Volume,
    Image,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum RemovalTarget {
    /// By its ID.
    Container(String),
    /// By the exact value of its label.
    Project(String),
    /// By its ID, with no `sha256:`.
    Image(String),
}

/// Why an item is not offered, or was kept.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "kebab-case")]
pub enum KeptWhy {
    /// Containers that stay use it.
    UsedBy,
    /// Images that stay are built on it.
    BuiltOn,
    /// Containers that stay share a namespace of it, and Podman refuses then.
    NeededBy,
    /// It belongs to a pod of Podman, and goes only with the pod.
    PodInfra,
    /// The engine removes it with its container, which was made with `--rm`.
    GoesWithContainer,
    /// Podman removes this untagged parent with the image.
    GoesWithImage,
    /// A stop removes the container, and nothing says which volumes go then.
    VolumesUnknown,
    /// Its name is none that a call may hold.
    OddName,
    /// It has a name by digest in another repository.
    OtherNames,
    /// Something that goes with it was not confirmed.
    NotConfirmed,
    /// It is no part of what is removed now.
    NotPart,
    /// It has other tags than the confirmed ones.
    Changed,
    /// The engine did not remove it, and says why.
    Refused,
    /// The engine could not be read right before the removal.
    NotRead,
    /// The command-line program of the engine is not on this machine.
    NoProgram,
    /// The time for one removal ended before its turn.
    NoTime,
    /// The daemon stopped before its turn.
    Stopping,
}

/// One object of a plan.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct RemovalItem {
    pub kind: ItemKind,
    pub id: String,
    pub name: String,
    /// In bytes; only of an image.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub size: Option<u64>,
    pub offered: bool,
    pub selected: bool,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub why: Option<KeptWhy>,
    /// The names of what `why` speaks of.
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub used_by: Vec<String>,
    /// Every tag that goes with the image.
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub tags: Vec<String>,
    /// The ID of the item that takes this one with it.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub goes_with: Option<String>,
}

/// An item that the operator confirmed.
#[derive(Debug, Clone, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct ConfirmedItem {
    pub kind: ItemKind,
    pub id: String,
    /// The tags of an image that the operator saw.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub tags: Vec<String>,
}

/// An object that stays, or that stayed in part.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct KeptItem {
    pub kind: ItemKind,
    pub id: String,
    pub why: KeptWhy,
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub used_by: Vec<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub engine_text: Option<EngineText>,
    /// The removal stopped this container.
    #[serde(skip_serializing_if = "std::ops::Not::not")]
    pub stopped: bool,
    /// The tags of the image that are gone.
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub tags_gone: Vec<String>,
}

/// An object that is gone, or of which nothing is known.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct ReportedItem {
    pub kind: ItemKind,
    pub id: String,
}

/// What became of each confirmed item.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize)]
pub struct RemovalReport {
    pub removed: Vec<ReportedItem>,
    pub kept: Vec<KeptItem>,
    /// The engine did not say what became of these.
    pub unknown: Vec<ReportedItem>,
}

impl FoundEngine {
    /// Everything that a removal of `target` can take, now. An empty plan is that of a
    /// target that is not there.
    pub async fn removal_plan(
        &self,
        target: &RemovalTarget,
    ) -> Result<Vec<RemovalItem>, EngineError> {
        let (engine, facts) = self.answered().ok_or(EngineCause::NotReachable)?;
        engine.removal_plan(facts.kind, target).await
    }

    /// Removes what `progress` holds of `target`, one after the other, and writes there
    /// what became of each. An error says that nothing was begun.
    pub async fn remove(
        &self,
        target: &RemovalTarget,
        progress: &RemovalProgress,
        is_ending: IsEnding<'_>,
    ) -> Result<(), EngineError> {
        let (engine, facts) = self.answered().ok_or(EngineCause::NotReachable)?;
        let on = (facts.kind, self.program());
        engine.remove(on, target, progress, is_ending).await
    }
}

impl Engine {
    /// The plan on an engine of this `kind`.
    pub async fn removal_plan(
        &self,
        kind: EngineKind,
        target: &RemovalTarget,
    ) -> Result<Vec<RemovalItem>, EngineError> {
        Ok(plan::plan(&self.seen(kind, target).await?, target))
    }

    /// The removal on an engine of this `kind`, whose command-line program is `program`:
    /// only WSL containers need it.
    pub async fn remove(
        &self,
        (kind, program): (EngineKind, Option<&TunnelCommand>),
        target: &RemovalTarget,
        progress: &RemovalProgress,
        is_ending: IsEnding<'_>,
    ) -> Result<(), EngineError> {
        let run = run::Run {
            engine: self,
            kind,
            program,
            target,
            progress,
            is_ending,
        };
        run.whole().await
    }
}
