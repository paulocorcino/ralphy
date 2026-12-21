//! The parsed status line the fold reads.

use serde_json::Value;

// The same type is in `ralphy-adapter-support/src/agent_state/fold.rs`, and it
// stays two copies: the daemon imports no adapter crate (ADR-0059 §5).
// jscpd:ignore-start
/// One line of the status file, as `ralphy hook status` (or a vendor plugin)
/// writes it (ADR-0085 D8). A field the vendor did not send is `None`.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct StatusLine {
    pub event: String,
    pub session_id: Option<String>,
    pub agent_id: Option<String>,
    pub tool_name: Option<String>,
    pub tool_use_id: Option<String>,
    pub question: Option<String>,
    pub notification_type: Option<String>,
    pub model: Option<String>,
    /// Why a session started, such as `startup` or `clear`.
    pub source: Option<String>,
    /// The background tasks the vendor counts at a turn end (ADR-0085 E2).
    pub background: Option<u32>,
    /// How many of the background tasks are subagents.
    pub background_subagents: Option<u32>,
    /// The vendor says a background task runs, with no count.
    pub background_busy: bool,
    /// Why a turn failed: `limit` or `error` (ADR-0085 F2).
    pub failure: Option<String>,
    /// When the usage limit of a `limit` failure resets, in UTC.
    pub resets_at: Option<String>,
    pub ts: String,
}

impl StatusLine {
    /// The line parsed from its JSON text, or `None` when the text is not a
    /// JSON object.
    pub fn parse(text: &str) -> Option<Self> {
        let v: Value = serde_json::from_str(text).ok()?;
        v.as_object()?;
        let field = |name: &str| {
            v.get(name)
                .and_then(Value::as_str)
                .filter(|s| !s.is_empty())
                .map(str::to_owned)
        };
        let count = |name: &str| {
            v.get(name)
                .and_then(Value::as_u64)
                .and_then(|n| u32::try_from(n).ok())
        };
        Some(StatusLine {
            event: field("event").unwrap_or_default(),
            session_id: field("session_id"),
            agent_id: field("agent_id"),
            tool_name: field("tool_name"),
            tool_use_id: field("tool_use_id"),
            question: field("question"),
            notification_type: field("notification_type"),
            model: field("model"),
            source: field("source"),
            background: count("background"),
            background_subagents: count("background_subagents"),
            background_busy: v.get("background_busy").and_then(Value::as_bool) == Some(true),
            failure: field("failure"),
            resets_at: field("resets_at"),
            ts: field("ts").unwrap_or_default(),
        })
    }
}
// jscpd:ignore-end
