//! The Engine family (ADR-0105 D10): the verbs that change a container or show
//! its values, and the shape of the container that a page names.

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
}

impl Verb {
    /// What this verb does with a container; `None` for a verb of another family.
    pub(crate) fn engine_action(self) -> Option<EngineAction> {
        use ContainerOperation::{Restart, Start, Stop};
        let operations = [
            (Verb::EngineContainerStart, EngineAction::Operate(Start)),
            (Verb::EngineContainerStop, EngineAction::Operate(Stop)),
            (Verb::EngineContainerRestart, EngineAction::Operate(Restart)),
            (Verb::EngineContainerReveal, EngineAction::Reveal),
        ];
        let own = operations.into_iter().find(|(verb, _)| *verb == self);
        own.map(|(_, operation)| operation)
    }
}

/// The container that an Engine verb names, each part in its shape.
#[derive(Debug, PartialEq, Eq)]
pub(crate) struct EngineTarget {
    /// The daemon of the engine; `None` for the one the page talks to.
    pub(crate) daemon: Option<String>,
    pub(crate) engine: EngineKey,
    pub(crate) id: ObjectId,
}

impl EngineTarget {
    /// `None` when a part is not there or has not its shape.
    pub(crate) fn of(payload: &Value) -> Option<Self> {
        let text = |name: &str| payload.get(name).and_then(Value::as_str);
        let daemon = match payload.get("daemon") {
            None | Some(Value::Null) => None,
            Some(daemon) => Some(daemon.as_str()?.to_owned()),
        };
        Some(Self {
            daemon,
            engine: EngineKey::parse(text("engine")?)?,
            id: ObjectId::parse(text("id")?)?,
        })
    }
}
