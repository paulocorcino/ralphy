//! The Engine family (ADR-0105 D10): the verbs that change a container, show its
//! values or measure the volumes, and the shape of what a page names.

use ralphy_containers::ContainerOperation;
use serde_json::Value;

use super::Verb;
use crate::containers::{EngineKey, ObjectId};

/// What an Engine verb does.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum EngineAction {
    Operate(ContainerOperation),
    /// Its reply holds secrets.
    Reveal,
    /// It takes the engine seconds.
    VolumeSizes,
}

impl Verb {
    /// What this verb does in an engine; `None` for a verb of another family.
    pub(crate) fn engine_action(self) -> Option<EngineAction> {
        use ContainerOperation::{Restart, Start, Stop};
        let operations = [
            (Verb::EngineContainerStart, EngineAction::Operate(Start)),
            (Verb::EngineContainerStop, EngineAction::Operate(Stop)),
            (Verb::EngineContainerRestart, EngineAction::Operate(Restart)),
            (Verb::EngineContainerReveal, EngineAction::Reveal),
            (Verb::EngineVolumeSize, EngineAction::VolumeSizes),
        ];
        let own = operations.into_iter().find(|(verb, _)| *verb == self);
        own.map(|(_, operation)| operation)
    }
}

/// What an Engine verb does, and to what.
#[derive(Debug, PartialEq, Eq)]
pub(crate) enum EngineTask {
    Operate(ContainerOperation, ObjectId),
    Reveal(ObjectId),
    VolumeSizes,
}

/// The engine that an Engine verb names, and what it names there, each part in its
/// shape.
#[derive(Debug, PartialEq, Eq)]
pub(crate) struct EngineTarget {
    /// The daemon of the engine; `None` for the one the page talks to.
    pub(crate) daemon: Option<String>,
    pub(crate) engine: EngineKey,
    pub(crate) task: EngineTask,
}

impl EngineTarget {
    /// `None` when a part that `action` needs is not there or has not its shape.
    pub(crate) fn of(action: EngineAction, payload: &Value) -> Option<Self> {
        let text = |name: &str| payload.get(name).and_then(Value::as_str);
        let id = || ObjectId::parse(text("id")?);
        let daemon = match payload.get("daemon") {
            None | Some(Value::Null) => None,
            Some(daemon) => Some(daemon.as_str()?.to_owned()),
        };
        let task = match action {
            EngineAction::Operate(operation) => EngineTask::Operate(operation, id()?),
            EngineAction::Reveal => EngineTask::Reveal(id()?),
            EngineAction::VolumeSizes => EngineTask::VolumeSizes,
        };
        Some(Self {
            daemon,
            engine: EngineKey::parse(text("engine")?)?,
            task,
        })
    }
}
