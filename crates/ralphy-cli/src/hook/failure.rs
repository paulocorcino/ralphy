//! Why a turn failed, read from the vendor's failure event (ADR-0085 F2). Only
//! the kind and the reset time reach the status line, never the error text.

use ralphy_core::ResetAt;
use serde_json::{Map, Value};

use crate::cli::HookVendor;

/// Why a turn, or one model request of it, failed.
enum Failure {
    /// The account reached a usage limit; the reset, when the text names one.
    Limit(Option<ResetAt>),
    Error,
}

/// The `failure` and `resets_at` keys of a line, only for a failure event.
pub(super) fn fields(vendor: HookVendor, value: &Value) -> Map<String, Value> {
    let failure = match vendor {
        HookVendor::Claude => claude(value),
        HookVendor::Codex => codex(value),
        HookVendor::Antigravity => antigravity(value),
        // The OpenCode plugin writes its own lines.
        HookVendor::OpenCode | HookVendor::Copilot => None,
    };
    let mut fields = Map::new();
    match failure {
        None => {}
        Some(Failure::Error) => {
            fields.insert("failure".into(), "error".into());
        }
        Some(Failure::Limit(reset)) => {
            fields.insert("failure".into(), "limit".into());
            if let Some(at) = reset.and_then(|r| r.at) {
                fields.insert("resets_at".into(), ralphy_time::secs_z(at).into());
            }
        }
    }
    fields
}

/// Claude's `StopFailure` names the kind in `error`, and its message names the
/// reset.
fn claude(value: &Value) -> Option<Failure> {
    let text = |name: &str| value.get(name).and_then(Value::as_str);
    if text("hook_event_name") != Some("StopFailure") {
        return None;
    }
    if text("error") != Some("rate_limit") {
        return Some(Failure::Error);
    }
    let reset = text("last_assistant_message").and_then(ralphy_agent_claude::limit_reset);
    Some(Failure::Limit(reset))
}

/// Codex's `PostModelRequest` gives the result of one request, so only a
/// `failed` one carries a failure.
fn codex(value: &Value) -> Option<Failure> {
    let text = |name: &str| value.get(name).and_then(Value::as_str);
    if text("hook_event_name") != Some("PostModelRequest") || text("status") != Some("failed") {
        return None;
    }
    let limit = text("error").and_then(ralphy_agent_codex::usage_limit);
    Some(limit.map_or(Failure::Error, Failure::Limit))
}

/// `agy` sends a `Stop` for a failed turn too: its reason is `ERROR`, and
/// `error` has the text.
fn antigravity(value: &Value) -> Option<Failure> {
    let text = |name: &str| value.get(name).and_then(Value::as_str);
    if text("hook_event_name") != Some("Stop") || text("terminationReason") != Some("ERROR") {
        return None;
    }
    let limit = text("error").and_then(ralphy_agent_antigravity::usage_limit);
    Some(limit.map_or(Failure::Error, Failure::Limit))
}

#[cfg(test)]
mod tests;
