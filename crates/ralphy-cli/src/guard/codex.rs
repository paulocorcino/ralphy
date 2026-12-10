//! The guard's answer to Codex: a denial is one JSON line on stdout,
//! `{"decision":"block","reason":"..."}`, and the exit code is 0 either way.
// ADR-0100 D4a: codex-cli 0.173.0 reports an exit 2 as Failed and runs the
// command; the JSON block line stops it (measured 2026-12-06).

use std::process::ExitCode;

use serde_json::json;

/// Print the answer to `reason` (`None` allows) and return its exit code.
pub(super) fn answer(reason: Option<&str>) -> ExitCode {
    let (line, code) = reply(reason);
    if let Some(line) = line {
        outln!("{line}");
    }
    code
}

/// The stdout line and the exit code for `reason`: no line allows.
pub(super) fn reply(reason: Option<&str>) -> (Option<String>, ExitCode) {
    let line = reason.map(|reason| json!({ "decision": "block", "reason": reason }).to_string());
    (line, ExitCode::SUCCESS)
}
