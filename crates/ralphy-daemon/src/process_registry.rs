//! The process registry (ADR-0088 D1): the one owner of the fact "which
//! processes belong to which console". It keeps one row per process of each
//! console with a container, from the container's events and a resync of its
//! member list (D6). A difference between the two goes to the daemon log.

use std::collections::BTreeMap;
use std::io;
use std::sync::{Arc, Mutex, OnceLock, PoisonError};
use std::time::{SystemTime, UNIX_EPOCH};

use ralphy_proc_util::container::{ContainerMode, MemberEvent, ProcessFacts, Totals};
use ralphy_proc_util::process::StartTime;

use crate::session::SessionId;

mod events;
mod kind;
mod observers;
mod rows;

#[cfg(windows)]
pub(crate) use events::start_job_reader;
pub(crate) use events::start_resync;
use kind::Kind;
pub(crate) use kind::{Activity, Turn, Turns};
use observers::Observers;
pub(crate) use observers::{survey, Metrics, Observer, ObserverGuard};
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

    /// The totals of the container; unknown by default.
    fn totals(&self) -> Totals {
        Totals::default()
    }

    /// The turns and the last input of the console; none by default.
    fn activity(&self) -> Activity {
        Activity::default()
    }
}

/// One row of a console as the process view shows it: the row and its kind.
#[derive(Debug, serde::Serialize)]
pub(crate) struct RowView {
    #[serde(flatten)]
    row: ProcessRow,
    kind: &'static str,
}

struct Console {
    mode: ContainerMode,
    members: Arc<dyn Members>,
    rows: Vec<ProcessRow>,
    read_at: u64,
    /// The first process that entered: the console's root, as `(pid, start)`.
    root: Option<(u32, Option<StartTime>)>,
    sample: Option<Sample>,
    last_input: Option<u64>,
}

/// What the last sample of a console read.
struct Sample {
    totals: Totals,
    work: u32,
}

/// The rows of every console this daemon hosts in a container.
#[derive(Default)]
pub(crate) struct Registry {
    consoles: Mutex<BTreeMap<SessionId, Console>>,
    observers: OnceLock<Arc<Observers>>,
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
            root: None,
            sample: None,
            last_input: None,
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
        let count = u32::try_from(console.member_count()).unwrap_or(u32::MAX);
        let mut summary = ProcessSummary::unsampled(console.mode, count, console.read_at);
        summary.last_activity = console.last_activity();
        if let Some(sample) = &console.sample {
            summary.memory = sample.totals.memory;
            summary.commit = sample.totals.commit;
            summary.cpu_ms = sample.totals.cpu_ms;
            summary.work = Some(sample.work);
        }
        Some(summary)
    }

    /// The rows of console `id`, each with its kind; `None` when it keeps no rows for it.
    pub(crate) fn rows(&self, id: SessionId) -> Option<Vec<RowView>> {
        let turns = self.source(id)?.activity().turns;
        let consoles = self.lock();
        let console = consoles.get(&id)?;
        let view = |row: &ProcessRow| {
            let kind = kind::kind(row, console.is_agent_process(row), turns.as_ref());
            RowView {
                row: row.clone(),
                kind: match kind {
                    Kind::Agent => "agent",
                    Kind::Work => "work",
                },
            }
        };
        Some(console.rows.iter().map(view).collect())
    }

    /// The console whose member is the process `(pid, start)`; `None` when no
    /// console holds it (ADR-0107 D4). A row whose start is unknown never matches.
    pub(crate) fn console_of(&self, pid: u32, start: StartTime) -> Option<SessionId> {
        let consoles = self.lock();
        let holds = |console: &Console| {
            console
                .rows
                .iter()
                .any(|row| row.is_member() && row.pid == pid && row.start == Some(start))
        };
        consoles
            .iter()
            .find_map(|(id, console)| holds(console).then_some(*id))
    }

    /// The I/O bytes the last sample of console `id` read; `None` when unknown.
    pub(crate) fn io_bytes(&self, id: SessionId) -> Option<u64> {
        self.lock().get(&id)?.sample.as_ref()?.totals.io_bytes
    }

    /// Adds `observer`: the consoles are sampled while the guard lives.
    pub(crate) fn observe(self: &Arc<Self>, observer: Observer) -> ObserverGuard {
        let registry = Arc::downgrade(self);
        let observers = self.observers.get_or_init(|| {
            Observers::new(Arc::new(move |metrics| {
                if let Some(registry) = registry.upgrade() {
                    registry.sample_all(metrics);
                }
            }))
        });
        observers.acquire(observer)
    }

    fn sample_all(&self, metrics: Metrics) {
        let ids: Vec<SessionId> = self.lock().keys().copied().collect();
        for id in ids {
            self.sample(id, metrics);
        }
    }

    /// Reads every metric of console `id` once, with no observer.
    pub(crate) fn sample_once(&self, id: SessionId) {
        self.sample(id, Metrics::ALL);
    }

    /// Reads `metrics` of console `id` and keeps them for its summary.
    fn sample(&self, id: SessionId, metrics: Metrics) {
        let Some(members) = self.source(id) else {
            return;
        };
        let facts = if metrics.per_process {
            members.members().map(|pids| members.facts(&pids)).ok()
        } else {
            None
        };
        let totals = metrics.totals.then(|| members.totals());
        let activity = members.activity();
        let mut consoles = self.lock();
        let Some(console) = consoles.get_mut(&id) else {
            return;
        };
        for facts in facts.iter().flatten() {
            if let Some(row) = console
                .rows
                .iter_mut()
                .find(|r| r.is_member() && r.is(facts))
            {
                row.sampled(facts);
            }
        }
        let totals = totals
            .or_else(|| console.sample.as_ref().map(|s| s.totals))
            .unwrap_or_default();
        let work = console.work_count(activity.turns.as_ref());
        console.sample = Some(Sample { totals, work });
        console.last_input = activity.last_input;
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
        let turns = members.activity().turns;
        let mut consoles = self.lock();
        let Some(console) = consoles.get_mut(&id) else {
            return;
        };
        let at = now();
        let (entered, left) = console.match_members(alive, at);
        console.read_at = at;
        // With no observer, no later sample corrects the count.
        let work = console.work_count(turns.as_ref());
        if let Some(sample) = &mut console.sample {
            sample.work = work;
        }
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
    #[cfg_attr(
        all(not(windows), not(test)),
        expect(dead_code, reason = "only a job reports its members")
    )]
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
        self.root.get_or_insert((facts.pid, facts.start));
        self.rows.push(ProcessRow::entered(facts, at));
        self.forget_old_rows();
    }

    /// How many members are work processes, by the console's `turns`.
    fn work_count(&self, turns: Option<&Turns>) -> u32 {
        let work = self.rows.iter().filter(|row| {
            row.is_member() && kind::kind(row, self.is_agent_process(row), turns) == Kind::Work
        });
        u32::try_from(work.count()).unwrap_or(u32::MAX)
    }

    /// Whether `row` is the root, or the agent the launcher started: a job
    /// keeps its launcher alive as the root, and the agent is its child.
    fn is_agent_process(&self, row: &ProcessRow) -> bool {
        let Some((pid, start)) = self.root else {
            return false;
        };
        let is_root = row.pid == pid && row.start == start;
        let launcher_child = self.mode == ContainerMode::Job && row.parent == Some(pid);
        is_root || launcher_child
    }

    /// The later of the last input and the last row that entered or left.
    fn last_activity(&self) -> Option<u64> {
        let rows = self
            .rows
            .iter()
            .map(|r| r.left_at.unwrap_or(r.entered_at))
            .max();
        rows.max(self.last_input)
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
mod holder_tests;
#[cfg(test)]
mod tests;
