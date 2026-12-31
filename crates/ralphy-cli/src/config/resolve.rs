//! Run-time resolution of the run knobs (ADR-0010): a per-run flag, then the
//! persisted `settings.json` value, then a default.

use anyhow::{anyhow, bail, Result};
use ralphy_core::{BranchMode, Effort};

/// Resolve a vendor-neutral optional model knob (ADR-0010). Precedence: `flag`,
/// then the persisted `settings.json` value, then `None` (the adapter resolves
/// its own default). Empty strings on either source are treated as unset.
pub(crate) fn resolve_optional_model(
    flag: Option<String>,
    persisted: Option<String>,
) -> Option<String> {
    flag.filter(|s| !s.is_empty())
        .or_else(|| persisted.filter(|s| !s.is_empty()))
}

/// Resolve the `OpenCode` execution model from the per-run flag and the
/// persisted setting (ADR-0010). Precedence: `exec_model` flag > persisted
/// `opencode.model` > `None` (`OpenCode` resolves its own default). Empty
/// strings are treated as unset.
pub(crate) fn resolve_opencode_model(
    exec_model: Option<String>,
    persisted: Option<String>,
) -> Option<String> {
    resolve_optional_model(exec_model, persisted)
}

/// Resolve a string-valued run knob (ADR-0010). Precedence: per-run `flag` >
/// persisted `settings.json` value > hardcoded `default`. Empty strings on
/// either source are treated as unset so they fall through to the next slot.
pub(crate) fn resolve_str(
    flag: Option<String>,
    persisted: Option<String>,
    default: &str,
) -> String {
    flag.filter(|s| !s.is_empty())
        .or_else(|| persisted.filter(|s| !s.is_empty()))
        .unwrap_or_else(|| default.to_owned())
}

/// The effort word of one phase for one agent, or `None` for the vendor's
/// default (ADR-0044, amendment 2026-12-31). Precedence: the phase's `flag` >
/// the agent's `own` key > `shared`, the persisted `claude.*_effort`. `own`
/// stays text, because Copilot has levels that [`Effort`] does not have; an
/// empty one is unset.
pub(crate) fn resolve_effort(
    flag: Option<Effort>,
    own: Option<&str>,
    shared: Option<Effort>,
) -> Option<String> {
    let own = own.filter(|word| !word.is_empty()).map(str::to_owned);
    flag.map(|word| word.to_string())
        .or(own)
        .or_else(|| shared.map(|word| word.to_string()))
}

/// Read the persisted `claude.*_effort` named `key`. A wrong value in a
/// hand-edited file is an error that names the key.
pub(crate) fn parse_shared_effort(key: &str, persisted: Option<&str>) -> Result<Option<Effort>> {
    persisted
        .filter(|word| !word.is_empty())
        .map(|word| {
            word.parse::<Effort>()
                .map_err(|e| anyhow!("{key} in settings.json: {e}"))
        })
        .transpose()
}

/// Resolve the effective queue assignee filter. Precedence:
/// `--assignee X` (non-empty) > `--no-assignee` (forces `None`) >
/// persisted `queue.assignee` (non-empty) > `None` (no filter). Empty strings on
/// either source are treated as unset, matching [`resolve_str`].
pub(crate) fn resolve_assignee(
    flag: Option<&str>,
    no_assignee: bool,
    persisted: Option<&str>,
) -> Option<String> {
    if let Some(a) = flag.filter(|s| !s.is_empty()) {
        return Some(a.to_owned());
    }
    if no_assignee {
        return None;
    }
    persisted.filter(|s| !s.is_empty()).map(str::to_owned)
}

/// Resolve a `u64`-valued run knob (ADR-0010). Precedence: per-run `flag` >
/// persisted `settings.json` value > hardcoded `default`.
pub(crate) fn resolve_u64(flag: Option<u64>, persisted: Option<u64>, default: u64) -> u64 {
    flag.or(persisted).unwrap_or(default)
}

/// The base of a new run branch when no flag and no setting names one.
pub(crate) const DEFAULT_BASE_BRANCH: &str = "origin/main";

/// An on/off setting that is not set is off.
pub(crate) fn resolve_switch(persisted: Option<bool>) -> bool {
    persisted.unwrap_or(false)
}

/// Resolve the effective Remote Control switch (#148). Precedence:
/// `--remote-control` > `--no-remote-control` > persisted `remote_control` >
/// `false` (OFF by default).
pub(crate) fn resolve_remote_control(
    remote_control: bool,
    no_remote_control: bool,
    persisted: Option<bool>,
) -> bool {
    if remote_control {
        true
    } else if no_remote_control {
        false
    } else {
        resolve_switch(persisted)
    }
}

/// Parse a persisted/`config set` `branch_mode` string into the core enum.
/// Accepts the lowercase canonical forms `"new"` / `"current"`; any other value
/// is a hard error so an invalid setting fails loud rather than silently
/// resolving to a default. The single validation path shared by `config set`
/// and run-time resolution keeps `ralphy-core`'s [`BranchMode`] serde-free.
pub(crate) fn parse_branch_mode(value: &str) -> Result<BranchMode> {
    match value {
        "new" => Ok(BranchMode::New),
        "current" => Ok(BranchMode::Current),
        other => bail!("branch_mode must be 'new' or 'current', got '{other}'"),
    }
}

#[cfg(test)]
mod tests;
