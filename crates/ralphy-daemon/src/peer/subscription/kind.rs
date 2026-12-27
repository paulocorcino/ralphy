//! The kinds of the shared peer subscription: the payload each one asks for, and
//! what it keeps of the frames before.

use std::collections::BTreeSet;

use serde_json::{Map, Value};

use crate::machine::View;

/// The levels of the `machine` kind, from the least to the most a peer sends.
const MACHINE_LEVELS: [&str; 2] = ["meter", "detail"];

/// The kinds a peer subscription serves, a closed set.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub(crate) enum SharedKind {
    Machine,
}

impl SharedKind {
    /// The kind of the socket channel on the peer.
    pub(super) fn name(self) -> &'static str {
        match self {
            SharedKind::Machine => "machine",
        }
    }

    /// The one open payload that asks for what each of `payloads` asks for.
    pub(super) fn union(self, payloads: &[Value]) -> Value {
        match self {
            SharedKind::Machine => machine_union(payloads),
        }
    }

    /// The payload to open again with when the peer refused `payload`: the
    /// least it may serve; `None` when `payload` asks for no more than that.
    pub(super) fn fallback(self, payload: &Value) -> Option<Value> {
        match self {
            SharedKind::Machine => {
                let least = MACHINE_LEVELS[0];
                let level = payload.get("level").and_then(Value::as_str);
                (level != Some(least)).then(|| serde_json::json!({ "level": least, "own": true }))
            }
        }
    }

    /// Put into `frame` what the peer sent in an earlier frame of this open
    /// only, as last kept in `kept`, so a hold that comes later reads it too.
    pub(super) fn carry(self, kept: &mut Map<String, Value>, frame: &mut Value) {
        match self {
            SharedKind::Machine => carry_parts(kept, frame),
        }
    }
}

/// The performance view's history comes in the first frame of an open only,
/// and the top and ports views only after their reads changed.
fn carry_parts(kept: &mut Map<String, Value>, frame: &mut Value) {
    let parts = [
        (format!("/views/{}", View::Performance.name()), "history"),
        ("/views".to_owned(), View::Top.name()),
        ("/views".to_owned(), View::Ports.name()),
    ];
    for (path, key) in parts {
        let Some(object) = frame.pointer_mut(&path).and_then(Value::as_object_mut) else {
            continue;
        };
        let id = format!("{path}/{key}");
        match (object.get(key), kept.get(&id)) {
            (Some(part), _) => {
                kept.insert(id, part.clone());
            }
            (None, Some(part)) => {
                object.insert(key.to_owned(), part.clone());
            }
            (None, None) => {}
        }
    }
}

/// The deepest level any hold asks for, its own machine only, and every view.
fn machine_union(payloads: &[Value]) -> Value {
    let level = MACHINE_LEVELS
        .iter()
        .rev()
        .find(|known| {
            payloads
                .iter()
                .any(|p| p.get("level").and_then(Value::as_str) == Some(**known))
        })
        .copied()
        .unwrap_or("meter");
    let views: BTreeSet<&str> = payloads
        .iter()
        .filter_map(|p| p.get("views").and_then(Value::as_array))
        .flatten()
        .filter_map(Value::as_str)
        .collect();
    let mut union = Map::new();
    union.insert("level".to_owned(), level.into());
    union.insert("own".to_owned(), true.into());
    if !views.is_empty() {
        union.insert("views".to_owned(), serde_json::json!(views));
    }
    Value::Object(union)
}
