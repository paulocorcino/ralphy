//! The main action of an inactive console (ADR-0083 amendment 2026-12-20,
//! D21). The launch for its desk record does the same: it continues exactly
//! when this says Continue.

use serde::{Deserialize, Serialize};

use super::SessionManager;
use crate::session::Agent;

/// What a click on an inactive console does.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum MainAction {
    /// Start the agent on the same conversation.
    Continue,
    /// Start a new conversation in the same console.
    StartNew,
}

impl SessionManager {
    /// The idle time, in minutes, after which the daemon deactivated the
    /// inactive console of `record` by itself; `None` when it did not.
    pub(crate) fn idle_end(&self, record: &str) -> Option<u32> {
        self.custody.kept(record)?.idle_minutes
    }

    /// The main action of the inactive console of the desk record `record`:
    /// Continue when its conversation and its agent can continue and
    /// `folder_exists(repo, checkout)` says its folder is still there.
    pub fn main_action(
        &self,
        record: &str,
        folder_exists: impl FnOnce(&str, Option<&str>) -> bool,
    ) -> MainAction {
        let Some(kept) = self.custody.kept(record) else {
            return MainAction::StartNew;
        };
        let can = kept.continues && Agent::from_query(&kept.agent).is_some_and(Agent::can_continue);
        if can && folder_exists(&kept.repo, kept.checkout.as_deref()) {
            MainAction::Continue
        } else {
            MainAction::StartNew
        }
    }
}
