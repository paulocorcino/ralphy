//! A Grok Build payload under the names the status line reads, and the line with
//! the reset of a usage limit (ADR-0114 D13). The payload has most names in
//! both spellings; measured with 2.0.31.

use ralphy_core::ResetAt;
use serde_json::{json, Value};

/// The tool Grok Build asks the operator a question with.
pub(super) const QUESTION_TOOL: &str = "ask_user_question";

/// The names only Grok Build's own spelling has, and the line's name for each.
const RENAMED: [(&str, &str); 2] = [
    ("backgroundTasks", "background_tasks"),
    ("notificationType", "notification_type"),
];

/// `value` with the names of the line. Two lines need more than a name:
///
/// - A subagent's line has the subagent's own session id, and no `agent_id`.
/// - The end of a session sends a `Stop` too, which ends no turn.
pub(super) fn fields(mut value: Value) -> Value {
    let Some(map) = value.as_object_mut() else {
        return value;
    };
    for (from, to) in RENAMED {
        if let Some(found) = map.remove(from) {
            map.insert(to.into(), found);
        }
    }
    if map.contains_key("subagentType") && !map.contains_key("agent_id") {
        if let Some(id) = map.get("session_id").cloned() {
            map.insert("agent_id".into(), id);
        }
    }
    if map.get("reason").and_then(Value::as_str) == Some("shutdown") {
        map.insert("hook_event_name".into(), "SessionEnd".into());
    }
    value
}

/// The second line of a usage limit: when the plan starts again. The event has
/// no reset, and the read of the plan takes some seconds, so the state does not
/// wait for it.
pub(super) fn reset_line(line: &str, read: impl FnOnce() -> Option<ResetAt>) -> Option<String> {
    let line: Value = serde_json::from_str(line).ok()?;
    if line.get("failure").and_then(Value::as_str) != Some("limit") {
        return None;
    }
    let at = ralphy_time::secs_z(read()?.at?);
    let reset = json!({
        "event": "LimitReset",
        "session_id": line.get("session_id"),
        "resets_at": at,
        "ts": line.get("ts"),
    });
    Some(reset.to_string())
}

#[cfg(test)]
mod tests;
