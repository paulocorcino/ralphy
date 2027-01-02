//! `ralphy config get`: the resolved value of every supported key, as text
//! for a person or as JSON for the daemon's config Query verb.

use anyhow::Result;
use ralphy_agent_antigravity::AntigravitySettings;
use ralphy_agent_claude::ClaudeSettings;
use ralphy_agent_copilot::CopilotSettings;
use ralphy_agent_grok::GrokSettings;
use ralphy_agent_opencode::OpenCodeSettings;
use ralphy_core::{git, Settings, Workspace};

/// Every agent section of the settings, read once for the two views.
struct AgentSections {
    opencode: OpenCodeSettings,
    claude: ClaudeSettings,
    copilot: CopilotSettings,
    grok: GrokSettings,
    agy: AntigravitySettings,
}

impl AgentSections {
    fn load(s: &Settings) -> Result<Self> {
        Ok(Self {
            opencode: s.agent_settings(OpenCodeSettings::SECTION)?,
            claude: s.agent_settings(ClaudeSettings::SECTION)?,
            copilot: s.agent_settings(CopilotSettings::SECTION)?,
            grok: s.agent_settings(GrokSettings::SECTION)?,
            agy: s.agent_settings(AntigravitySettings::SECTION)?,
        })
    }
}

/// The text view of the `claude` section.
fn print_claude(claude: ClaudeSettings) {
    print_str("claude.plan_model", claude.plan_model);
    print_str("claude.plan_effort", claude.plan_effort);
    print_str("claude.default_exec_model", claude.default_exec_model);
    print_str("claude.exec_effort", claude.exec_effort);
    print_number("claude.max_minutes_per_issue", claude.max_minutes_per_issue);
    outln!("claude.console_name = {}", claude.console_name);
    outln!(
        "claude.console_classic_screen = {}",
        claude.console_classic_screen
    );
    print_number("claude.console_context_limit", claude.console_context_limit);
    print_str(
        "claude.console_subagent_model",
        claude.console_subagent_model,
    );
    outln!(
        "claude.console_subagent_model_force = {}",
        claude.console_subagent_model_force
    );
    outln!(
        "claude.run_without_guard_proof_i_understand_the_risk = {}",
        claude.run_without_guard_proof_i_understand_the_risk
    );
}

pub(crate) fn get(ws: &Workspace, json: bool) -> Result<()> {
    if json {
        outln!("{}", serde_json::to_string(&config_json(ws)?)?);
        return Ok(());
    }
    let s = Settings::load(ws)?;
    let AgentSections {
        opencode,
        claude,
        copilot,
        grok,
        agy,
    } = AgentSections::load(&s)?;
    for warning in removed_section_warnings(&s) {
        eoutln!("{warning}");
    }
    print_str("opencode.model", opencode.model);
    print_str("verify.command", s.verify.command);
    match s.verify.require_verify_gate {
        Some(b) => outln!("verify.require_verify_gate = {b}"),
        None => outln!("verify.require_verify_gate: not set"),
    }
    print_number("verify.timeout_minutes", s.verify.timeout_minutes);
    print_number("idle_minutes", s.idle_minutes);
    print_str("base_branch", s.base_branch);
    print_str("branch_mode", s.branch_mode);
    print_str("files.encoding", s.files.encoding);
    print_number("files.upload_max_mb", s.files.upload_max_mb);
    print_number("runs.keep", s.runs.keep);
    match s.runs.agent_push_i_understand_the_risk {
        Some(b) => outln!("runs.agent_push_i_understand_the_risk = {b}"),
        None => outln!("runs.agent_push_i_understand_the_risk: not set"),
    }
    match s.worktree.allow_outside {
        Some(b) => outln!("worktree.allow_outside = {b}"),
        None => outln!("worktree.allow_outside: not set"),
    }
    print_str("worktree.copy", Some(s.worktree.copy.join(", ")));
    print_str("worktree.share", Some(s.worktree.share.join(", ")));
    match s.remote_control {
        Some(b) => outln!("remote_control = {b}"),
        None => outln!("remote_control: not set"),
    }
    print_str("queue.assignee", s.queue.assignee);
    match s.queue.trust_all_comments {
        Some(b) => outln!("queue.trust_all_comments = {b}"),
        None => outln!("queue.trust_all_comments: not set"),
    }
    print_claude(claude);
    print_str("copilot.plan_model", copilot.plan_model);
    print_str("copilot.exec_model", copilot.exec_model);
    print_str("copilot.plan_effort", copilot.plan_effort);
    print_str("copilot.exec_effort", copilot.exec_effort);
    outln!(
        "copilot.allow_builtin_mcp_servers_i_understand_the_risk = {}",
        copilot.allow_builtin_mcp_servers_i_understand_the_risk
    );
    outln!("grok.allow_paid_usage = {}", grok.allow_paid_usage);
    outln!(
        "grok.run_without_guard_proof_i_understand_the_risk = {}",
        grok.run_without_guard_proof_i_understand_the_risk
    );
    print_str("antigravity.plan_model", agy.plan_model);
    print_str("antigravity.exec_model", agy.exec_model);
    print_str("antigravity.plan_effort", agy.plan_effort);
    print_str("antigravity.exec_effort", agy.exec_effort);
    outln!(
        "antigravity.run_without_guard_proof_i_understand_the_risk = {}",
        agy.run_without_guard_proof_i_understand_the_risk
    );
    outln!(
        "antigravity.console_agent_workflow_i_understand_the_risk = {}",
        agy.console_agent_workflow_i_understand_the_risk
    );
    // The CloudEvents sink knobs come from the global per-repo store, printed for
    // the current repo's slug (the token masked).
    let slug = git::project_slug(ws.repo_root());
    let events = crate::events::config::shown(&slug);
    print_str("events.url", events.url);
    print_str("events.token", events.token);
    Ok(())
}

/// Build the resolved-config JSON object the daemon's config Query verb reads:
/// every supported key mapped to its resolved value or JSON `null`. `events.token`
/// is MASKED (never echoed in full), mirroring the human `get`. Keys match
/// [`super::SUPPORTED_KEYS`]; the daemon parses this verbatim.
pub(super) fn config_json(ws: &Workspace) -> Result<serde_json::Value> {
    let s = Settings::load(ws)?;
    let slug = git::project_slug(ws.repo_root());
    let events = crate::events::config::shown(&slug);
    let mut all = agents_json(AgentSections::load(&s)?);
    let general = serde_json::json!({
        "base_branch": s.base_branch,
        "branch_mode": s.branch_mode,
        "remote_control": s.remote_control,
        "queue.assignee": s.queue.assignee,
        "queue.trust_all_comments": s.queue.trust_all_comments,
        "verify.command": s.verify.command,
        "verify.require_verify_gate": s.verify.require_verify_gate,
        "verify.timeout_minutes": s.verify.timeout_minutes,
        "idle_minutes": s.idle_minutes,
        "files.encoding": s.files.encoding,
        "files.upload_max_mb": s.files.upload_max_mb,
        "runs.keep": s.runs.keep,
        "runs.agent_push_i_understand_the_risk": s.runs.agent_push_i_understand_the_risk,
        "worktree.allow_outside": s.worktree.allow_outside,
        "worktree.copy": names_json(s.worktree.copy),
        "worktree.share": names_json(s.worktree.share),
        "events.url": events.url,
        "events.token": events.token,
    });
    if let (Some(all), serde_json::Value::Object(general)) = (all.as_object_mut(), general) {
        all.extend(general);
    }
    Ok(all)
}

/// The keys of the agent sections, for [`config_json`].
fn agents_json(sections: AgentSections) -> serde_json::Value {
    let AgentSections {
        opencode,
        claude,
        copilot,
        grok,
        agy,
    } = sections;
    serde_json::json!({
        "opencode.model": opencode.model,
        "claude.plan_model": claude.plan_model,
        "claude.plan_effort": claude.plan_effort,
        "claude.default_exec_model": claude.default_exec_model,
        "claude.exec_effort": claude.exec_effort,
        "claude.max_minutes_per_issue": claude.max_minutes_per_issue,
        "claude.console_name": claude.console_name,
        "claude.console_classic_screen": claude.console_classic_screen,
        "claude.console_context_limit": claude.console_context_limit,
        "claude.console_subagent_model": claude.console_subagent_model,
        "claude.console_subagent_model_force": claude.console_subagent_model_force,
        "claude.run_without_guard_proof_i_understand_the_risk":
            claude.run_without_guard_proof_i_understand_the_risk,
        "copilot.plan_model": copilot.plan_model,
        "copilot.exec_model": copilot.exec_model,
        "copilot.plan_effort": copilot.plan_effort,
        "copilot.exec_effort": copilot.exec_effort,
        "copilot.allow_builtin_mcp_servers_i_understand_the_risk":
            copilot.allow_builtin_mcp_servers_i_understand_the_risk,
        "grok.allow_paid_usage": grok.allow_paid_usage,
        "grok.run_without_guard_proof_i_understand_the_risk":
            grok.run_without_guard_proof_i_understand_the_risk,
        "antigravity.plan_model": agy.plan_model,
        "antigravity.exec_model": agy.exec_model,
        "antigravity.plan_effort": agy.plan_effort,
        "antigravity.exec_effort": agy.exec_effort,
        "antigravity.run_without_guard_proof_i_understand_the_risk":
            agy.run_without_guard_proof_i_understand_the_risk,
        "antigravity.console_agent_workflow_i_understand_the_risk":
            agy.console_agent_workflow_i_understand_the_risk,
    })
}

/// The JSON of a list; an empty one is a setting that is not set.
fn names_json(names: Vec<String>) -> Option<Vec<String>> {
    (!names.is_empty()).then_some(names)
}

/// Print one `key = value` / `key: not set` line for an optional number.
fn print_number(key: &str, value: Option<u64>) {
    print_str(key, value.map(|n| n.to_string()));
}

/// Print one `key = value` / `key: not set` line for an optional string knob,
/// treating an empty string as unset.
fn print_str(key: &str, value: Option<String>) {
    match value.filter(|v| !v.is_empty()) {
        Some(v) => outln!("{key} = {v}"),
        None => outln!("{key}: not set"),
    }
}

/// One warning for each section an older version stored for an agent that was
/// replaced: it is ignored.
pub(super) fn removed_section_warnings(s: &Settings) -> Vec<&'static str> {
    [
        (
            "gemini",
            concat!(
                "warning: the stored gemini settings are ignored, because the Gemini agent ",
                "was removed; use antigravity.plan_model and antigravity.exec_model instead"
            ),
        ),
        (
            "cursor",
            concat!(
                "warning: the stored cursor settings are ignored, because Grok Build replaced ",
                "the Cursor agent; remove them with `ralphy config unset ",
                "cursor.allow_codebase_indexing_i_understand_the_risk`"
            ),
        ),
    ]
    .into_iter()
    .filter(|(section, _)| s.extra.contains_key(*section))
    .map(|(_, warning)| warning)
    .collect()
}
