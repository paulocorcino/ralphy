//! The keys of the agent sections of `.ralphy/settings.json`: `opencode.*`,
//! `claude.*`, `copilot.*`, `cursor.*` and `antigravity.*`.

use anyhow::{anyhow, bail, Context, Result};
use ralphy_agent_antigravity::AntigravitySettings;
use ralphy_agent_claude::ClaudeSettings;
use ralphy_agent_copilot::CopilotSettings;
use ralphy_agent_cursor::CursorSettings;
use ralphy_agent_opencode::OpenCodeSettings;
use ralphy_core::{Effort, Settings};
use ralphy_proc_util::claude_console::{CONTEXT_LIMIT, SUBAGENT_MODELS};

/// Load-mutate-store the Claude section of the settings. The section is opaque
/// JSON to the core; a malformed section is a hard error here (unlike run-time
/// resolution, which warns and defaults) so `config set` fails loud.
fn with_claude(s: &mut Settings, f: impl FnOnce(&mut ClaudeSettings)) -> Result<()> {
    let mut c: ClaudeSettings = s.agent_settings(ClaudeSettings::SECTION)?;
    f(&mut c);
    s.set_agent_settings(ClaudeSettings::SECTION, &c)
}

/// Load-mutate-store the `OpenCode` section; same contract as [`with_claude`].
fn with_opencode(s: &mut Settings, f: impl FnOnce(&mut OpenCodeSettings)) -> Result<()> {
    let mut o: OpenCodeSettings = s.agent_settings(OpenCodeSettings::SECTION)?;
    f(&mut o);
    s.set_agent_settings(OpenCodeSettings::SECTION, &o)
}

/// Load-mutate-store the Copilot section; same contract as [`with_claude`].
fn with_copilot(s: &mut Settings, f: impl FnOnce(&mut CopilotSettings)) -> Result<()> {
    let mut c: CopilotSettings = s.agent_settings(CopilotSettings::SECTION)?;
    f(&mut c);
    s.set_agent_settings(CopilotSettings::SECTION, &c)
}

/// Load-mutate-store the Antigravity section; same contract as [`with_claude`].
fn with_antigravity(s: &mut Settings, f: impl FnOnce(&mut AntigravitySettings)) -> Result<()> {
    let mut a: AntigravitySettings = s.agent_settings(AntigravitySettings::SECTION)?;
    f(&mut a);
    s.set_agent_settings(AntigravitySettings::SECTION, &a)
}

/// Load-mutate-store the Cursor section; same contract as [`with_claude`].
fn with_cursor(s: &mut Settings, f: impl FnOnce(&mut CursorSettings)) -> Result<()> {
    let mut c: CursorSettings = s.agent_settings(CursorSettings::SECTION)?;
    f(&mut c);
    s.set_agent_settings(CursorSettings::SECTION, &c)
}

/// A context limit the daemon passes on, in tokens.
fn parse_context_limit(key: &str, value: &str) -> Result<u64> {
    value
        .parse::<u64>()
        .ok()
        .filter(|n| CONTEXT_LIMIT.contains(n))
        .ok_or_else(|| {
            // The range comes first: a toast shows only the start of a long line.
            anyhow!(
                "use {} to {} tokens for {key}, not '{value}'",
                CONTEXT_LIMIT.start(),
                CONTEXT_LIMIT.end()
            )
        })
}

/// A subagent model the daemon passes on.
fn parse_subagent_model(key: &str, value: &str) -> Result<String> {
    if !SUBAGENT_MODELS.contains(&value) {
        bail!(
            "{key} must be one of {}, got '{value}'",
            SUBAGENT_MODELS.join(", ")
        );
    }
    Ok(value.to_owned())
}

/// Set a key of an agent section (`opencode.*`, `claude.*`, `copilot.*`,
/// `cursor.*`).
pub(super) fn set_agent_key(s: &mut Settings, key: &str, value: &str) -> Result<()> {
    match key {
        "opencode.model" => with_opencode(s, |o| o.model = Some(value.to_owned()))?,
        "claude.plan_model" => with_claude(s, |c| c.plan_model = Some(value.to_owned()))?,
        "claude.plan_effort" | "claude.exec_effort" => set_claude_effort(s, key, value)?,
        "claude.default_exec_model" => {
            with_claude(s, |c| c.default_exec_model = Some(value.to_owned()))?;
        }
        "claude.max_minutes_per_issue" => {
            let n = value.parse::<u64>().with_context(|| {
                format!(
                    "claude.max_minutes_per_issue must be a non-negative integer \
                     (0 disables the per-issue cap), got '{value}'"
                )
            })?;
            with_claude(s, |c| c.max_minutes_per_issue = Some(n))?;
        }
        "claude.console_name" => {
            let b = value
                .parse::<bool>()
                .with_context(|| format!("{key} must be 'true' or 'false', got '{value}'"))?;
            with_claude(s, |c| c.console_name = b)?;
        }
        "claude.console_classic_screen" => {
            let b = value
                .parse::<bool>()
                .with_context(|| format!("{key} must be 'true' or 'false', got '{value}'"))?;
            with_claude(s, |c| c.console_classic_screen = b)?;
        }
        "claude.console_context_limit" => {
            let n = parse_context_limit(key, value)?;
            with_claude(s, |c| c.console_context_limit = Some(n))?;
        }
        "claude.console_subagent_model" => {
            let model = parse_subagent_model(key, value)?;
            with_claude(s, |c| c.console_subagent_model = Some(model))?;
        }
        "claude.console_subagent_model_force" => {
            let b = value
                .parse::<bool>()
                .with_context(|| format!("{key} must be 'true' or 'false', got '{value}'"))?;
            with_claude(s, |c| c.console_subagent_model_force = b)?;
        }
        // The escape of the hook proof (ADR-0072 D6): local-only, the daemon
        // refuses to set it.
        "claude.run_without_guard_proof_i_understand_the_risk" => {
            let b = value
                .parse::<bool>()
                .with_context(|| format!("{key} must be 'true' or 'false', got '{value}'"))?;
            with_claude(s, |c| c.run_without_guard_proof_i_understand_the_risk = b)?;
        }
        "copilot.plan_model" => with_copilot(s, |c| c.plan_model = Some(value.to_owned()))?,
        "copilot.exec_model" => with_copilot(s, |c| c.exec_model = Some(value.to_owned()))?,
        "copilot.plan_effort" | "copilot.exec_effort" => set_copilot_effort(s, key, value)?,
        // The verbosity IS the safety feature (ADR-0041 D7): the hatch gives
        // Copilot back a credentialled MCP server that can open a PR on its own.
        "copilot.allow_builtin_mcp_servers_i_understand_the_risk" => {
            let b = value
                .parse::<bool>()
                .with_context(|| format!("{key} must be 'true' or 'false', got '{value}'"))?;
            with_copilot(s, |c| c.allow_builtin_mcp_servers_i_understand_the_risk = b)?;
        }
        "antigravity.plan_model" | "antigravity.exec_model" => {
            set_antigravity_model(s, key, value)?;
        }
        "antigravity.plan_effort" | "antigravity.exec_effort" => {
            set_antigravity_effort(s, key, value)?;
        }
        // The escape of the hook proof: local-only, the daemon refuses to set it.
        "antigravity.run_without_guard_proof_i_understand_the_risk" => {
            let b = value
                .parse::<bool>()
                .with_context(|| format!("{key} must be 'true' or 'false', got '{value}'"))?;
            with_antigravity(s, |a| a.run_without_guard_proof_i_understand_the_risk = b)?;
        }
        // The ADE Settings may set it too, by an operator's session (ADR-0093 D2).
        "antigravity.console_agent_workflow_i_understand_the_risk" => {
            let b = value
                .parse::<bool>()
                .with_context(|| format!("{key} must be 'true' or 'false', got '{value}'"))?;
            with_antigravity(s, |a| a.console_agent_workflow_i_understand_the_risk = b)?;
        }
        // Same reasoning, a different capability (ADR-0042 D6): the hatch lets a
        // run upload the operator's repository to the vendor. Ralphy never denies
        // the capability — it denies a SILENT one.
        "cursor.allow_codebase_indexing_i_understand_the_risk" => {
            let b = value
                .parse::<bool>()
                .with_context(|| format!("{key} must be 'true' or 'false', got '{value}'"))?;
            with_cursor(s, |c| c.allow_codebase_indexing_i_understand_the_risk = b)?;
        }
        _ => unreachable!(),
    }
    Ok(())
}

/// Set `claude.plan_effort` or `claude.exec_effort` to a core effort level.
fn set_claude_effort(s: &mut Settings, key: &str, value: &str) -> Result<()> {
    value.parse::<Effort>().map_err(anyhow::Error::msg)?;
    let plan = key == "claude.plan_effort";
    with_claude(s, |c| {
        let slot = if plan {
            &mut c.plan_effort
        } else {
            &mut c.exec_effort
        };
        *slot = Some(value.to_owned());
    })
}

/// Set `antigravity.plan_effort` or `antigravity.exec_effort` to a core effort level.
fn set_antigravity_effort(s: &mut Settings, key: &str, value: &str) -> Result<()> {
    value.parse::<Effort>().map_err(anyhow::Error::msg)?;
    let plan = key == "antigravity.plan_effort";
    with_antigravity(s, |a| {
        let slot = if plan {
            &mut a.plan_effort
        } else {
            &mut a.exec_effort
        };
        *slot = Some(value.to_owned());
    })
}

/// One word of `[a-z0-9.-]` that starts with `[a-z0-9]`, so the id is never
/// read as a flag of `agy`.
fn is_agy_model_id(value: &str) -> bool {
    let id_char = |c: char| c.is_ascii_lowercase() || c.is_ascii_digit();
    value.starts_with(id_char) && value.chars().all(|c| id_char(c) || c == '.' || c == '-')
}

/// Set `antigravity.plan_model` or `antigravity.exec_model`. The id list changes
/// with each agy update, so only the shape is checked by [`is_agy_model_id`].
/// The CLI refuses an unknown id itself.
fn set_antigravity_model(s: &mut Settings, key: &str, value: &str) -> Result<()> {
    let value = value.trim();
    if !is_agy_model_id(value) {
        bail!(
            "{key} must be one model id of lowercase letters, digits, '.' and '-', \
             starting with a letter or digit, got '{value}'"
        );
    }
    let plan = key == "antigravity.plan_model";
    with_antigravity(s, |a| {
        let slot = if plan {
            &mut a.plan_model
        } else {
            &mut a.exec_model
        };
        *slot = Some(value.to_owned());
    })
}

/// Set `copilot.plan_effort` or `copilot.exec_effort`.
///
/// Validated here, not at run time: an unrankable level is silently
/// dropped by the adapter's clamp, so an unvalidated typo would persist as
/// a setting that `config get` reports as set and that does nothing.
fn set_copilot_effort(s: &mut Settings, key: &str, value: &str) -> Result<()> {
    if !ralphy_agent_copilot::is_known_effort(value) {
        bail!("{key} must be a Copilot reasoning-effort level, got '{value}'");
    }
    let plan = key == "copilot.plan_effort";
    with_copilot(s, |c| {
        let slot = if plan {
            &mut c.plan_effort
        } else {
            &mut c.exec_effort
        };
        *slot = Some(value.to_owned());
    })
}

/// Clear a key of an agent section.
pub(super) fn unset_agent_key(s: &mut Settings, key: &str) -> Result<()> {
    match key {
        "opencode.model" => with_opencode(s, |o| o.model = None)?,
        "claude.plan_model" => with_claude(s, |c| c.plan_model = None)?,
        "claude.plan_effort" => with_claude(s, |c| c.plan_effort = None)?,
        "claude.default_exec_model" => with_claude(s, |c| c.default_exec_model = None)?,
        "claude.exec_effort" => with_claude(s, |c| c.exec_effort = None)?,
        "claude.max_minutes_per_issue" => with_claude(s, |c| c.max_minutes_per_issue = None)?,
        "claude.console_name" => with_claude(s, |c| c.console_name = false)?,
        "claude.console_classic_screen" => {
            with_claude(s, |c| c.console_classic_screen = false)?;
        }
        "claude.console_context_limit" => with_claude(s, |c| c.console_context_limit = None)?,
        "claude.console_subagent_model" => {
            with_claude(s, |c| c.console_subagent_model = None)?;
        }
        "claude.console_subagent_model_force" => {
            with_claude(s, |c| c.console_subagent_model_force = false)?;
        }
        "claude.run_without_guard_proof_i_understand_the_risk" => with_claude(s, |c| {
            c.run_without_guard_proof_i_understand_the_risk = false;
        })?,
        "copilot.plan_model" => with_copilot(s, |c| c.plan_model = None)?,
        "copilot.exec_model" => with_copilot(s, |c| c.exec_model = None)?,
        "copilot.plan_effort" => with_copilot(s, |c| c.plan_effort = None)?,
        "copilot.exec_effort" => with_copilot(s, |c| c.exec_effort = None)?,
        "copilot.allow_builtin_mcp_servers_i_understand_the_risk" => with_copilot(s, |c| {
            c.allow_builtin_mcp_servers_i_understand_the_risk = false;
        })?,
        "cursor.allow_codebase_indexing_i_understand_the_risk" => with_cursor(s, |c| {
            c.allow_codebase_indexing_i_understand_the_risk = false;
        })?,
        "antigravity.plan_model" => with_antigravity(s, |a| a.plan_model = None)?,
        "antigravity.exec_model" => with_antigravity(s, |a| a.exec_model = None)?,
        "antigravity.plan_effort" => with_antigravity(s, |a| a.plan_effort = None)?,
        "antigravity.exec_effort" => with_antigravity(s, |a| a.exec_effort = None)?,
        "antigravity.run_without_guard_proof_i_understand_the_risk" => {
            with_antigravity(s, |a| {
                a.run_without_guard_proof_i_understand_the_risk = false;
            })?;
        }
        "antigravity.console_agent_workflow_i_understand_the_risk" => {
            with_antigravity(s, |a| {
                a.console_agent_workflow_i_understand_the_risk = false;
            })?;
        }
        _ => unreachable!(),
    }
    Ok(())
}
