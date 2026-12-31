//! The limits the operator set for this repo's Claude consoles, as the
//! variables Claude Code reads (ADR-0113).

use std::path::Path;

use ralphy_proc_util::claude_console::{CONTEXT_LIMIT, SUBAGENT_MODELS};
use serde_json::Value;

use super::settings_section;

/// Claude Code's context limit, in tokens. A plain number: a value such as
/// `250k` needs 2.1.304.
const CONTEXT_LIMIT_ENV: &str = "CLAUDE_CODE_AUTO_COMPACT_WINDOW";
/// The model of a subagent when neither the call nor its definition names one.
const SUBAGENT_MODEL_ENV: &str = "CLAUDE_CODE_SUBAGENT_MODEL";
/// Every subagent runs on that model, whatever the call asks. Needs 2.1.257;
/// an older version ignores it.
const SUBAGENT_MODEL_FORCE_ENV: &str = "CLAUDE_CODE_SUBAGENT_MODEL_FORCE";

/// The variables for the limits in the `claude` section of
/// `<repo_root>/.ralphy/settings.json`. The daemon reparses the file, as it
/// does for [`claude_console_named`](super::claude_console_named), and a value
/// `ralphy config set` would refuse gives no variable: Claude Code then
/// chooses, as it does with no setting.
pub(super) fn claude_console_limits(repo_root: &Path) -> Vec<(&'static str, String)> {
    let Some(claude) = settings_section(repo_root, "claude") else {
        return Vec::new();
    };
    let mut env = Vec::new();
    let limit = claude.get("console_context_limit").and_then(Value::as_u64);
    if let Some(tokens) = limit.filter(|n| CONTEXT_LIMIT.contains(n)) {
        env.push((CONTEXT_LIMIT_ENV, tokens.to_string()));
    }
    let model = claude.get("console_subagent_model").and_then(Value::as_str);
    if let Some(model) = model.filter(|m| SUBAGENT_MODELS.contains(m)) {
        env.push((SUBAGENT_MODEL_ENV, model.to_owned()));
        // Alone, the switch would put every subagent on the model of the
        // conversation, which nobody asked for.
        if claude.get("console_subagent_model_force") == Some(&Value::Bool(true)) {
            env.push((SUBAGENT_MODEL_FORCE_ENV, "1".to_owned()));
        }
    }
    env
}
