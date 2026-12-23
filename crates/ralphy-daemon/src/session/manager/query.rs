//! The read-only questions to the session table: list, find and look up.

use std::sync::PoisonError;
use std::time::SystemTime;

use super::{ManagedSession, SessionId, SessionInfo, SessionManager};

impl SessionManager {
    /// The live sessions, ordered by id (the `BTreeMap` key order).
    pub fn list(&self) -> Vec<SessionInfo> {
        self.list_at(SystemTime::now())
    }

    /// [`list`](Self::list) with the staleness clock supplied (ADR-0059 §6):
    /// what `/api/sessions` would say if it were asked at `now`.
    pub fn list_at(&self, now: SystemTime) -> Vec<SessionInfo> {
        self.sessions
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .values()
            .map(|s| self.shown(s, now))
            .collect()
    }

    /// Whether a live session of `repo` was spawned in the worktree `checkout`
    /// — the daemon's own `worktree.remove` gate (ADR-0063 §2): the CLI cannot
    /// see this table. A free console carries `checkout: None` and never matches.
    pub fn console_in(&self, repo: &str, checkout: &str) -> bool {
        self.sessions
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .values()
            .any(|s| s.info.repo == repo && s.info.checkout.as_deref() == Some(checkout))
    }

    /// A single session's identity, or `None` if it is not (or no longer) live.
    pub fn get(&self, id: SessionId) -> Option<SessionInfo> {
        self.sessions
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .get(&id)
            .map(|s| self.shown(s, SystemTime::now()))
    }

    /// The identity of `session` at `now`, with what the idle-time trigger
    /// does with it.
    fn shown(&self, session: &ManagedSession, now: SystemTime) -> SessionInfo {
        let mut info = session.info_at(now);
        info.automatic_sleep = self.auto_sleep.plan(info.id);
        info
    }

    /// Tell the pages to read the session list again.
    pub(crate) fn tell_changed(&self) {
        super::notify(&self.changes);
    }
}
