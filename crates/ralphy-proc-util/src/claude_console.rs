//! What a Claude console may be limited to: the values `ralphy config set`
//! accepts and the daemon passes on (ADR-0113). One rule, two readers.

use std::ops::RangeInclusive;

/// The context limits Claude Code takes, in tokens. It raises a smaller value
/// to the minimum and lowers a larger one to the window of the model
/// (`claude` 2.1.358).
pub const CONTEXT_LIMIT: RangeInclusive<u64> = 100_000..=1_000_000;

/// The model aliases a console's subagents may run on.
pub const SUBAGENT_MODELS: [&str; 4] = ["haiku", "sonnet", "opus", "fable"];
