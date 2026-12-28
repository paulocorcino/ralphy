//! The `containers` kind (ADR-0105 D13). A hold reads only the last frame, so a
//! `containers.dirty` that a load follows would be lost: each frame becomes the
//! sum of all of them.

use std::collections::BTreeMap;

use serde::Deserialize as _;
use serde_json::{Map, Value};

use crate::protocol::Command;

const CHANGES: &str = "changes";
const LOAD: &str = "load";

/// Everything a peer said on its channel until now.
#[derive(Debug, Default, PartialEq, serde::Deserialize)]
pub(crate) struct Heard {
    /// How many times the lists of each engine changed. An engine with no ID is
    /// under "".
    #[serde(default)]
    pub(crate) changes: BTreeMap<String, u64>,
    /// The payload of the last `containers.load` of this open.
    pub(crate) load: Option<Value>,
}

impl Heard {
    /// What `frame` holds; `None` for a frame that is no sum.
    pub(crate) fn of(frame: &Command) -> Option<Self> {
        Self::deserialize(&frame.payload).ok()
    }
}

/// The one open of this kind: the peer's own engines only, so two daemons that
/// are peers of each other never loop.
pub(super) fn own_list() -> Value {
    serde_json::json!({ "level": "list", "own": true })
}

/// Adds `frame` to `kept`, and makes it the sum.
pub(super) fn join(kept: &mut Map<String, Value>, frame: &mut Command) {
    match frame.verb.as_str() {
        "containers.dirty" => count(kept, frame.payload.get("engine").and_then(Value::as_str)),
        "containers.load" => {
            kept.insert(LOAD.to_owned(), frame.payload.take());
        }
        verb => tracing::debug!(verb, "a peer sent a containers frame that is not known"),
    }
    frame.payload = Value::Object(kept.clone());
}

fn count(kept: &mut Map<String, Value>, engine: Option<&str>) {
    let changes = kept.entry(CHANGES).or_insert_with(|| Map::new().into());
    if let Some(changes) = changes.as_object_mut() {
        let times = changes
            .entry(engine.unwrap_or_default())
            .or_insert(0.into());
        *times = (times.as_u64().unwrap_or(0) + 1).into();
    }
}

/// The counts go on, so a reader never takes a new change for an old one.
pub(super) fn keep_changes(kept: &mut Map<String, Value>) {
    kept.remove(LOAD);
}
