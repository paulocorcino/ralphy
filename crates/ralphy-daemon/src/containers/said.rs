//! The words of an engine in a reply (ADR-0105 D17). Only an operator session
//! gets them, from its own daemon or through a relay: another machine client could
//! write them to a log.

use ralphy_containers::EngineText;
use serde_json::Value;

use super::{OneRead, View};

/// `reply` with `text` beside its failure.
pub(crate) fn with_engine_text(mut reply: Value, text: Option<&EngineText>) -> Value {
    if let (Some(fields), Some(text)) = (reply.as_object_mut(), text) {
        fields.insert("engine_text".to_owned(), serde_json::json!(text));
    }
    reply
}

impl View {
    /// The same view for a caller that gets no such text, and no removal.
    pub(crate) fn without_engine_text(mut self) -> Self {
        if let Self::On(engines) = &mut self {
            for engine in engines {
                engine.hide_from_machine();
            }
        }
        self
    }
}

impl<T> OneRead<T> {
    /// The same read for a caller that gets no such text.
    pub(crate) fn without_engine_text(mut self) -> Self {
        if let Self::NotRead { failure } = &mut self {
            failure.engine_text = None;
        }
        self
    }
}
