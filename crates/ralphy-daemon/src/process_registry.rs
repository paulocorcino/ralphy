//! The process registry (ADR-0088 D1): the one owner of the fact "which
//! processes belong to which console". It keeps one row per process of each
//! console with a container, from the container's events and a resync of its
//! member list (D6). A difference between the two goes to the daemon log.

use std::collections::BTreeMap;
use std::io;
use std::sync::{Arc, Mutex, PoisonError};
use std::time::{SystemTime, UNIX_EPOCH};

use ralphy_proc_util::container::{ContainerMode, MemberEvent, ProcessFacts};

use crate::session::SessionId;

mod events;
mod rows;

#[cfg(windows)]
pub(crate) use events::start_job_reader;
pub(crate) use events::start_resync;
use rows::ProcessRow;
pub use rows::ProcessSummary;

/// The rows of processes that left, kept per console for the view.
const LEFT_ROWS_KEPT: usize = 256;

/// Where the registry reads the members of one console.
pub(crate) trait Members: Send + Sync {
    /// The pids of the members alive now.
    fn members(&self) -> io::Result<Vec<u32>>;

    /// The facts of each of `pids`, read from the operating system.
    fn facts(&self, pids: &[u32]) -> Vec<ProcessFacts> {
        let parents = ralphy_proc_util::container::parents(pids);
        pids.iter()
            .map(|&pid| {
                let mut facts = ralphy_proc_util::container::process_facts(pid);
                facts.parent = facts.parent.or_else(|| parents.get(&pid).copied());
                facts
            })
            .collect()
    }
}

struct Console {
    mode: ContainerMode,
    members: Arc<dyn Members>,
    rows: Vec<ProcessRow>,
    read_at: u64,
}

/// The rows of every console this daemon hosts in a container.
#[derive(Default)]
pub(crate) struct Registry {
    consoles: Mutex<BTreeMap<SessionId, Console>>,
}

impl std::fmt::Debug for Registry {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("Registry").finish_non_exhaustive()
    }
}

impl Registry {
    /// Starts to keep the rows of console `id`, and reads its members once.
    pub(crate) fn register(&self, id: SessionId, mode: ContainerMode, members: Arc<dyn Members>) {
        let console = Console {
            mode,
            members,
            rows: Vec::new(),
            read_at: now(),
        };
        self.lock().insert(id, console);
        self.resync(id);
    }

    /// Forgets console `id` and its rows.
    pub(crate) fn remove(&self, id: SessionId) {
        self.lock().remove(&id);
    }

    /// What the registry can tell about console `id`; `None` when it keeps no rows for it.
    pub(crate) fn summary(&self, id: SessionId) -> Option<ProcessSummary> {
        let consoles = self.lock();
        let console = consoles.get(&id)?;
        let count = console.rows.iter().filter(|r| r.is_member()).count();
        let count = u32::try_from(count).unwrap_or(u32::MAX);
        Some(ProcessSummary::unsampled(
            console.mode,
            count,
            console.read_at,
        ))
    }

    /// Reads the member list of every console again.
    pub(crate) fn resync_all(&self) {
        let ids: Vec<SessionId> = self.lock().keys().copied().collect();
        for id in ids {
            self.resync(id);
        }
    }

    /// Reads the member list of console `id` again, and makes the rows match it.
    pub(crate) fn resync(&self, id: SessionId) {
        let Some(members) = self.source(id) else {
            return;
        };
        let pids = match members.members() {
            Ok(pids) => pids,
            Err(e) => {
                tracing::debug!(console = id, error = %e, "reading the console's members");
                return;
            }
        };
        let alive = members.facts(&pids);
        let mut consoles = self.lock();
        let Some(console) = consoles.get_mut(&id) else {
            return;
        };
        let at = now();
        let (entered, left) = console.match_members(alive, at);
        console.read_at = at;
        if entered + left > 0 {
            tracing::info!(
                console = id,
                entered,
                left,
                "the resync found what no event reported"
            );
        }
    }

    /// Applies one event of the container whose key is `key`, the console id.
    pub(crate) fn on_event(&self, key: u64, event: MemberEvent) {
        let entered = match event {
            MemberEvent::Entered(pid) => match self.source(key) {
                Some(members) => members.facts(&[pid]).pop(),
                None => return,
            },
            MemberEvent::Left(_) | MemberEvent::Empty => None,
        };
        let mut consoles = self.lock();
        let Some(console) = consoles.get_mut(&key) else {
            return;
        };
        let at = now();
        match (event, entered) {
            (MemberEvent::Entered(_), Some(facts)) => console.enter(facts, at),
            (MemberEvent::Left(pid), _) => console.leave(|row| row.pid == pid, at),
            (MemberEvent::Empty, _) => console.leave(|_| true, at),
            (MemberEvent::Entered(_), None) => {}
        }
        console.read_at = at;
    }

    fn source(&self, id: SessionId) -> Option<Arc<dyn Members>> {
        self.lock().get(&id).map(|c| Arc::clone(&c.members))
    }

    fn lock(&self) -> std::sync::MutexGuard<'_, BTreeMap<SessionId, Console>> {
        self.consoles.lock().unwrap_or_else(PoisonError::into_inner)
    }
}

impl Console {
    /// Makes the member rows match `alive`. Returns how many rows entered and left.
    fn match_members(&mut self, alive: Vec<ProcessFacts>, at: u64) -> (usize, usize) {
        let mut left = 0;
        for row in self.rows.iter_mut().filter(|r| r.is_member()) {
            if !alive.iter().any(|facts| row.is(facts)) {
                row.left_at = Some(at);
                left += 1;
            }
        }
        let new: Vec<ProcessFacts> = alive
            .into_iter()
            .filter(|facts| !self.rows.iter().any(|r| r.is_member() && r.is(facts)))
            .collect();
        let entered = new.len();
        for facts in new {
            self.enter(facts, at);
        }
        (entered, left)
    }

    /// Adds the row of a process that entered. A member row with the same pid
    /// is an older process whose pid the system gave again: it has left.
    fn enter(&mut self, facts: ProcessFacts, at: u64) {
        if self.rows.iter().any(|r| r.is_member() && r.is(&facts)) {
            return;
        }
        self.leave(|row| row.pid == facts.pid, at);
        self.rows.push(ProcessRow::entered(facts, at));
        self.forget_old_rows();
    }

    fn leave(&mut self, which: impl Fn(&ProcessRow) -> bool, at: u64) {
        for row in self.rows.iter_mut().filter(|r| r.is_member() && which(r)) {
            row.left_at = Some(at);
        }
        self.forget_old_rows();
    }

    fn member_count(&self) -> usize {
        self.rows.iter().filter(|r| r.is_member()).count()
    }

    /// Keeps only the newest [`LEFT_ROWS_KEPT`] rows of processes that left.
    fn forget_old_rows(&mut self) {
        let mut extra = (self.rows.len() - self.member_count()).saturating_sub(LEFT_ROWS_KEPT);
        self.rows.retain(|row| {
            let drop = extra > 0 && !row.is_member();
            extra -= usize::from(drop);
            !drop
        });
    }
}

fn now() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map_or(0, |d| d.as_secs())
}

#[cfg(test)]
mod tests;
