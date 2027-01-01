//! The tokens of a run, from its `result` record (ADR-0114 D11): the sum of
//! every call of the run, with its subagents. `inputTokens` has no cached
//! tokens in it. A call that was stopped writes no record, so it has no count.

use ralphy_core::Usage;
use serde_json::Value;

use crate::outcome::{fold_stream, records};

/// The usage of the call that wrote `stdout`, asked to work with `model`.
pub(crate) fn parse_usage(stdout: &str, model: Option<&str>) -> Usage {
    let fold = fold_stream(stdout);
    let mut usage = asked_model_usage(fold.model.as_deref(), model);
    for record in records(stdout) {
        if record.get("type").and_then(Value::as_str) != Some("result") {
            continue;
        }
        let count = |key: &str| {
            let value = record.get("usage").and_then(|usage| usage.get(key));
            value.and_then(Value::as_u64).unwrap_or(0)
        };
        usage.input += count("inputTokens");
        usage.output += count("outputTokens");
        usage.cache_read += count("cacheReadTokens");
        usage.cache_creation += count("cacheWriteTokens");
    }
    usage
}

/// No tokens, with the model of the call.
pub(crate) fn asked_model_usage(named: Option<&str>, asked: Option<&str>) -> Usage {
    Usage {
        model: Some(crate::model::model_used(named, asked)),
        ..Default::default()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_tokens_of_a_run_are_the_ones_of_its_result() {
        let finished = include_str!("../fixtures/finished.jsonl");
        assert_eq!(
            parse_usage(finished, None),
            Usage {
                input: 40_400,
                output: 164,
                cache_read: 44_416,
                cache_creation: 0,
                model: Some("grok-4.7".to_owned()),
            }
        );
    }

    #[test]
    fn a_killed_run_has_its_model_and_no_tokens() {
        let killed = include_str!("../fixtures/killed.jsonl");
        assert_eq!(
            parse_usage(killed, Some("grok-4.6")),
            asked_model_usage(Some("grok-4.7"), None)
        );
    }
}
