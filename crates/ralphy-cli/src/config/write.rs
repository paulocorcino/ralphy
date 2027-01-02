//! `ralphy config set` and `config unset`: write one key to
//! `.ralphy/settings.json`, or to the global events store for `events.*`.

mod agents;
mod events;

use anyhow::{anyhow, bail, Context, Result};
use ralphy_core::{gitignore, Settings, Workspace};

use self::agents::{set_agent_key, unset_agent_key};
use super::{parse_branch_mode, require_known_key};

pub(crate) fn set(ws: &Workspace, key: &str, value: &str) -> Result<()> {
    require_known_key(key)?;
    if value.trim().is_empty() {
        bail!("value for '{key}' must not be empty — use `config unset {key}` to clear it");
    }
    // The CloudEvents sink knobs live in the global per-repo store
    // (`~/.ralphy/events.toml`), keyed by slug — never in `.ralphy/settings.json`
    // (ADR-0019). Route them there and return before the settings path.
    if key == "events.url" || key == "events.token" {
        return events::set(ws, key, value);
    }
    Settings::update(ws, |s| set_core_key(s, key, value))?;
    gitignore::ensure_ralphy_ignored(ws.repo_root())?;
    outln!("{key} = {value}");
    Ok(())
}

/// The names of a list, separated by commas. Whether a worktree can carry one is
/// checked when it is made (`checkouts::carry_over`).
fn parse_names(key: &str, value: &str) -> Result<Vec<String>> {
    let names = value.split(',').map(str::trim).filter(|n| !n.is_empty());
    let names: Vec<String> = names.map(str::to_owned).collect();
    if names.is_empty() {
        bail!("{key} must name at least one path, got '{value}'");
    }
    Ok(names)
}

/// Set a key of the core settings; a key of an agent section goes on to
/// [`set_agent_key`].
fn set_core_key(s: &mut Settings, key: &str, value: &str) -> Result<()> {
    match key {
        "verify.command" => s.verify.command = Some(value.to_owned()),
        "verify.require_verify_gate" => {
            let b = value.parse::<bool>().with_context(|| {
                format!("verify.require_verify_gate must be 'true' or 'false', got '{value}'")
            })?;
            s.verify.require_verify_gate = Some(b);
        }
        "verify.timeout_minutes" => {
            let minutes = value.parse::<u64>().ok().filter(|n| *n >= 1);
            let minutes = minutes.ok_or_else(|| {
                anyhow!("{key} must be a whole number of minutes, at least 1, got '{value}'")
            })?;
            s.verify.timeout_minutes = Some(minutes);
        }
        "idle_minutes" => {
            let minutes = value.parse::<u64>().with_context(|| {
                format!("{key} must be a whole number of minutes (0 turns it off), got '{value}'")
            })?;
            s.idle_minutes = Some(minutes);
        }
        "worktree.copy" => s.worktree.copy = parse_names(key, value)?,
        "worktree.share" => s.worktree.share = parse_names(key, value)?,
        "base_branch" => s.base_branch = Some(value.to_owned()),
        "files.encoding" => s.files.encoding = Some(value.to_owned()),
        "files.upload_max_mb" => {
            let n = value
                .parse::<u64>()
                .ok()
                .filter(|n| *n >= 1)
                .ok_or_else(|| {
                    anyhow!(
                        "files.upload_max_mb must be a whole number of MB, at least 1, \
                         got '{value}'"
                    )
                })?;
            s.files.upload_max_mb = Some(n);
        }
        "runs.keep" => {
            let n = value.parse::<u64>().with_context(|| {
                format!(
                    "runs.keep must be a non-negative integer (0 keeps every run folder), \
                     got '{value}'"
                )
            })?;
            s.runs.keep = Some(n);
        }
        "runs.agent_push_i_understand_the_risk" => {
            let b = value
                .parse::<bool>()
                .with_context(|| format!("{key} must be 'true' or 'false', got '{value}'"))?;
            s.runs.agent_push_i_understand_the_risk = Some(b);
        }
        "worktree.allow_outside" => {
            let b = value.parse::<bool>().with_context(|| {
                format!("worktree.allow_outside must be 'true' or 'false', got '{value}'")
            })?;
            s.worktree.allow_outside = Some(b);
        }
        "queue.assignee" => s.queue.assignee = Some(value.to_owned()),
        "queue.trust_all_comments" => {
            let b = value.parse::<bool>().with_context(|| {
                format!("queue.trust_all_comments must be 'true' or 'false', got '{value}'")
            })?;
            s.queue.trust_all_comments = Some(b);
        }
        "branch_mode" => {
            // Validate through the shared parser; store the canonical lowercase
            // string so resolution and `config get` see one form.
            parse_branch_mode(value)?;
            s.branch_mode = Some(value.to_owned());
        }
        "remote_control" => {
            let b = value.parse::<bool>().with_context(|| {
                format!("remote_control must be 'true' or 'false', got '{value}'")
            })?;
            s.remote_control = Some(b);
        }
        _ => set_agent_key(s, key, value)?,
    }
    Ok(())
}

/// The section and the field of a key that an older version stored for an agent
/// that was replaced.
fn removed_key(key: &str) -> Option<(&str, &str)> {
    let (section, field) = key.split_once('.')?;
    let known = match section {
        "gemini" => matches!(field, "plan_model" | "exec_model"),
        "cursor" => field == "allow_codebase_indexing_i_understand_the_risk",
        _ => false,
    };
    known.then_some((section, field))
}

/// Remove one key of a section of `removed_key`; the section goes with its
/// last key.
fn unset_removed_key(s: &mut Settings, name: &str, field: &str) {
    if let Some(section) = s.extra.get_mut(name).and_then(|v| v.as_object_mut()) {
        section.remove(field);
        if section.is_empty() {
            s.extra.remove(name);
        }
    }
}

pub(crate) fn unset(ws: &Workspace, key: &str) -> Result<()> {
    if let Some((section, field)) = removed_key(key) {
        Settings::update(ws, |s| {
            unset_removed_key(s, section, field);
            Ok(())
        })?;
        outln!("{key}: unset");
        return Ok(());
    }
    require_known_key(key)?;
    // The events sink knobs are cleared in the global store, not settings.json.
    if key == "events.url" || key == "events.token" {
        return events::unset(ws, key);
    }
    Settings::update(ws, |s| unset_key(s, key))?;
    outln!("{key}: unset");
    Ok(())
}

/// Clear a key that `require_known_key` accepts, other than `events.*`.
fn unset_key(s: &mut Settings, key: &str) -> Result<()> {
    match key {
        "verify.command" => s.verify.command = None,
        "verify.require_verify_gate" => s.verify.require_verify_gate = None,
        "verify.timeout_minutes" => s.verify.timeout_minutes = None,
        "idle_minutes" => s.idle_minutes = None,
        "worktree.copy" => s.worktree.copy.clear(),
        "worktree.share" => s.worktree.share.clear(),
        "base_branch" => s.base_branch = None,
        "files.encoding" => s.files.encoding = None,
        "files.upload_max_mb" => s.files.upload_max_mb = None,
        "runs.keep" => s.runs.keep = None,
        "runs.agent_push_i_understand_the_risk" => {
            s.runs.agent_push_i_understand_the_risk = None;
        }
        "worktree.allow_outside" => s.worktree.allow_outside = None,
        "queue.assignee" => s.queue.assignee = None,
        "queue.trust_all_comments" => s.queue.trust_all_comments = None,
        "branch_mode" => s.branch_mode = None,
        "remote_control" => s.remote_control = None,
        _ => unset_agent_key(s, key)?,
    }
    Ok(())
}
