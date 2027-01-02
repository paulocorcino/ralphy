//! What the record stream of one call says, and the [`Outcome`] it means
//! (ADR-0114 D9 and D10). A failed call writes no `result` record, so its
//! absence is a signal.

use std::fmt::Write as _;

use ralphy_adapter_support::{CompletionSignals, HeadlessRun};
use ralphy_core::{Outcome, ResetAt};
use serde_json::Value;

/// What one call wrote, without its usage.
#[derive(Debug, Default, PartialEq, Eq)]
pub(crate) struct GrokFold {
    /// The text of the last `assistant` record. `result.result` joins every
    /// message with no line break, so a sentinel is not on its own line there.
    pub(crate) final_text: String,
    pub(crate) session_id: Option<String>,
    /// The model the vendor chose, from `system/init`.
    pub(crate) model: Option<String>,
    /// A `result` record with `subtype: success` and no error flag.
    pub(crate) succeeded: bool,
    /// The commands that a hook or a permission rule stopped, with the reason.
    pub(crate) refused: Vec<String>,
}

/// Read the records of `stdout`. A line that is not JSON is skipped: a killed
/// call can end inside one.
pub(crate) fn fold_stream(stdout: &str) -> GrokFold {
    let mut fold = GrokFold::default();
    for record in records(stdout) {
        match text_of(&record, "type") {
            Some("system") => fold_init(&mut fold, &record),
            Some("assistant") => fold_message(&mut fold, &record),
            Some("result") => fold.succeeded = is_success(&record),
            Some("tool_call") => collect_refusals(&record, &mut fold.refused),
            _ => {}
        }
    }
    fold
}

/// The JSON records of a stream.
pub(crate) fn records(stdout: &str) -> impl Iterator<Item = Value> + '_ {
    stdout
        .lines()
        .filter_map(|line| serde_json::from_str(line.trim()).ok())
}

fn text_of<'a>(value: &'a Value, key: &str) -> Option<&'a str> {
    value.get(key).and_then(Value::as_str)
}

fn fold_init(fold: &mut GrokFold, record: &Value) {
    if text_of(record, "subtype") == Some("init") {
        fold.session_id = text_of(record, "session_id").map(str::to_owned);
        fold.model = text_of(record, "model").map(str::to_owned);
    }
}

/// Keep the text of this message when it has one.
fn fold_message(fold: &mut GrokFold, record: &Value) {
    let Some(parts) = record.pointer("/message/content").and_then(Value::as_array) else {
        return;
    };
    let text: String = parts
        .iter()
        .filter_map(|part| text_of(part, "text"))
        .collect();
    if !text.trim().is_empty() {
        fold.final_text = text;
    }
}

fn is_success(record: &Value) -> bool {
    text_of(record, "subtype") == Some("success")
        && record.get("is_error").and_then(Value::as_bool) != Some(true)
}

/// Find each `spawnError` in `value`. The key around it is the tool's own, so
/// the search is by shape and a new tool is found too.
fn collect_refusals(value: &Value, refused: &mut Vec<String>) {
    let Value::Object(map) = value else {
        return;
    };
    if let Some(error) = map.get("spawnError") {
        let command = text_of(error, "command").unwrap_or("a command");
        let why = text_of(error, "error").unwrap_or("no reason given");
        refused.push(format!("`{command}`: {why}"));
    }
    for child in map.values() {
        collect_refusals(child, refused);
    }
}

/// The start of an error line on stderr.
const ERROR: &str = "Error: ";

/// The vendor's error, when the call wrote one. The records are JSON, so a
/// transcript that quotes such a line never matches.
pub(crate) fn vendor_error(log: &str) -> Option<&str> {
    log.lines().find_map(|line| line.trim().strip_prefix(ERROR))
}

/// The words of a limit: the measured sentence is half an advertisement, so a
/// part of it is read (ADR-0040 C7).
const LIMIT_WORDS: [&str; 3] = ["usage limit", "rate limit", "quota"];

/// The sentence of a usage limit in the log of a call.
pub(crate) fn limit_sentence(log: &str) -> Option<&str> {
    let error = vendor_error(log)?;
    is_usage_limit(error).then_some(error)
}

/// Whether the vendor's error text says that the plan is used up. A busy
/// server has the same error class, and another text.
pub fn is_usage_limit(error: &str) -> bool {
    let lower = error.to_lowercase();
    LIMIT_WORDS.iter().any(|word| lower.contains(word))
}

/// The note of a limit stop: the vendor's words, and the commits it left.
pub(crate) fn limit_note(sentence: &str, committed: Option<&str>) -> String {
    let mut note = format!("grok stopped on a usage limit: {sentence}");
    if let Some(range) = committed {
        write!(
            note,
            ". The work already committed ({range}) stays on the branch; the issue stays open"
        )
        .expect(crate::WRITE_TO_STRING);
    }
    note
}

/// The outcome of an execute call, by the shared order (ADR-0023). `reset` is
/// when a limit ends, if the vendor said so.
pub(crate) fn classify(
    fold: &GrokFold,
    run: &HeadlessRun,
    committed: bool,
    reset: Option<ResetAt>,
) -> Outcome {
    let limited = !fold.succeeded && limit_sentence(&run.log).is_some();
    ralphy_adapter_support::classify(CompletionSignals {
        done: ralphy_adapter_support::done_sentinel(&fold.final_text),
        blocked: ralphy_adapter_support::blocked_reason(&fold.final_text),
        limit: limited.then_some(reset),
        committed,
        timed_out: run.timed_out,
        exited_ok: run.exited_cleanly,
        errored: !fold.succeeded,
    })
}

#[cfg(test)]
mod tests;
