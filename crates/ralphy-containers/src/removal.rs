//! The removal of containers, a compose project, images, volumes or networks (ADR-0105 D10, D16):
//! first a plan of what goes, then the removal of what the operator confirmed.
//! No call here uses force, and none is a prune: a refusal of the engine is final.

use std::time::Duration;

use serde::{Deserialize, Serialize};

use crate::TunnelCommand;
use crate::{Engine, EngineCause, EngineError, EngineKind, EngineText, FoundEngine};

mod alike;
mod blocked;
mod containers;
mod facts;
mod halt;
mod plan;
mod progress;
mod run;
mod seen;
mod steps;
mod volumes;

use facts::Facts;
pub use halt::{Halt, HaltNow};
pub use progress::{NamedItem, RemovalProgress};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum ItemKind {
    Container,
    Network,
    Volume,
    Image,
}

impl ItemKind {
    /// In the order of a removal.
    const EVERY: [Self; 4] = [Self::Container, Self::Network, Self::Volume, Self::Image];
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum RemovalTarget {
    /// By its ID.
    Container(String),
    /// By their IDs.
    Containers(Vec<String>),
    /// By the exact value of its label.
    Project(String),
    /// By its ID, with no `sha256:`.
    Image(String),
    /// By their names.
    Volumes(Vec<String>),
    /// By their IDs.
    Networks(Vec<String>),
}

/// Why an item is not offered, or was kept.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "kebab-case")]
pub enum KeptWhy {
    /// Containers that stay use it.
    UsedBy,
    /// Images that stay are built on it.
    BuiltOn,
    /// Containers that stay share a namespace of it, or require it.
    NeededBy,
    /// It belongs to a pod of Podman, and goes only with the pod.
    PodInfra,
    /// The engine removes it with its container, which was made with `--rm`.
    GoesWithContainer,
    /// Podman removes this untagged parent with the image.
    GoesWithImage,
    /// A stop removes the container, and nothing says which volumes go then.
    VolumesUnknown,
    /// Every engine of this kind has this network.
    BuiltIn,
    /// Its name is none that a call may hold.
    OddName,
    /// It has a name by digest in another repository.
    OtherNames,
    /// Something that goes with it was not confirmed.
    NotConfirmed,
    /// It is no part of what is removed now.
    NotPart,
    /// It has other tags than the confirmed ones, or it is another volume of that name.
    Changed,
    /// The engine did not remove it, and says why.
    Refused,
    /// The engine, or one container of it, could not be read right before the removal.
    NotRead,
    /// The history of an image could not be read, so nothing says what is built on this one.
    HistoryNotRead,
    /// The command-line program of the engine is not on this machine.
    NoProgram,
    /// The time for one removal ended before its turn.
    NoTime,
    /// The daemon stopped before its turn.
    Stopping,
    /// The operator stopped the removal before its turn.
    Cancelled,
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
    /// In the words of the engine; only of a volume, whose name can come back.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub created: Option<String>,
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

/// Everything that a removal can take.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize)]
pub struct RemovalPlan {
    pub items: Vec<RemovalItem>,
    /// The containers of the project name more than one folder: two projects can have the
    /// same name.
    #[serde(skip_serializing_if = "std::ops::Not::not")]
    pub several_folders: bool,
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
    /// The `created` of a volume that the operator saw.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub created: Option<String>,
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

/// An object that is gone.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct ReportedItem {
    pub kind: ItemKind,
    pub id: String,
}

/// An object of which the engine did not say what became of it.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct UnknownItem {
    pub kind: ItemKind,
    pub id: String,
    /// The removal stopped this container.
    #[serde(skip_serializing_if = "std::ops::Not::not")]
    pub stopped: bool,
    /// The tags of the image that are gone.
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub tags_gone: Vec<String>,
}

/// What became of each confirmed item.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize)]
pub struct RemovalReport {
    pub removed: Vec<ReportedItem>,
    pub kept: Vec<KeptItem>,
    pub unknown: Vec<UnknownItem>,
    /// The volumes of Podman that were gone too after the call for another one, whose name
    /// is the start of theirs. Nothing says who removed them.
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub gone_too: Vec<String>,
    /// The volumes that Podman can take for a confirmed one could not be looked for after
    /// the call, so one of them may be gone.
    #[serde(skip_serializing_if = "std::ops::Not::not")]
    pub alike_unchecked: bool,
}

impl FoundEngine {
    /// Everything that a removal of `target` can take, now. An empty plan is that of a
    /// target that is not there.
    pub async fn removal_plan(&self, target: &RemovalTarget) -> Result<RemovalPlan, EngineError> {
        let (engine, facts) = self.answered().ok_or(EngineCause::NotReachable)?;
        engine.removal_plan(facts.kind, target).await
    }

    /// Removes what `progress` holds of `target`, one after the other, and writes there what
    /// became of each. `limit` is for the whole; each call has its own without it. An error
    /// says that nothing was begun. The caller runs one removal at a time on an engine: two
    /// can remove more than was confirmed.
    pub async fn remove(
        &self,
        target: &RemovalTarget,
        progress: &RemovalProgress,
        limit: Option<Duration>,
        halt: HaltNow<'_>,
    ) -> Result<(), EngineError> {
        let (engine, facts) = self.answered().ok_or(EngineCause::NotReachable)?;
        let on = (facts.kind, self.program());
        engine.remove(on, target, progress, (limit, halt)).await
    }
}

impl Engine {
    /// The plan on an engine of this `kind`.
    pub async fn removal_plan(
        &self,
        kind: EngineKind,
        target: &RemovalTarget,
    ) -> Result<RemovalPlan, EngineError> {
        // The histories of the images take the longest, and only an image needs them.
        let asked: &[ItemKind] = match target {
            RemovalTarget::Volumes(_) => &[ItemKind::Volume],
            RemovalTarget::Networks(_) => &[ItemKind::Network],
            RemovalTarget::Container(_)
            | RemovalTarget::Containers(_)
            | RemovalTarget::Project(_)
            | RemovalTarget::Image(_) => &ItemKind::EVERY,
        };
        let seen = self.seen(kind, target, asked, Facts::default());
        Ok(plan::plan(&seen.await?, target))
    }

    /// The removal on an engine of this `kind`, whose command-line program is `program`:
    /// only WSL containers need it.
    pub async fn remove(
        &self,
        (kind, program): (EngineKind, Option<&TunnelCommand>),
        target: &RemovalTarget,
        progress: &RemovalProgress,
        (limit, halt): (Option<Duration>, HaltNow<'_>),
    ) -> Result<(), EngineError> {
        let run = run::Run {
            engine: self,
            kind,
            program,
            target,
            progress,
            halt,
        };
        run.within(limit).await
    }
}
