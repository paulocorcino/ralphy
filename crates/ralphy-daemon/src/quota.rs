//! The **plan quota** of this daemon's agents (ADR-0098 D2, D4, D5, D8): the
//! last **quota reading** of each agent, the interest that makes a read due,
//! and the tick that starts the due reads. A read is a `ralphy quota read`
//! child ([`runner`]); the route answers what [`fold`] makes of a reading and
//! never waits for a read.

mod fold;
mod lock;
mod reading;
mod runner;
mod schedule;
mod setting;
mod store;

use std::collections::BTreeMap;
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex, OnceLock, PoisonError};
use std::time::Duration;

use jiff::{SignedDuration, Timestamp};

use crate::dispatch::{agent_flag, ralphy_exe, ProcessSpawner};
use crate::session::{Agent, SessionManager};
pub(crate) use fold::{Reading, Shown};
use lock::{Lock, VersionSource};
#[cfg(test)]
pub(crate) use reading::{parse, Line};
pub(crate) use runner::{Outcome, Runner};
use schedule::{Facts, Failures, Interest};
use setting::Setting;

/// How often the daemon looks for due reads.
pub(crate) const TICK: Duration = Duration::from_secs(30);

/// A quota request of a page counts as interest this long (D4).
pub(crate) const ASKED_WITHIN: SignedDuration = SignedDuration::from_mins(2);

/// What the route shows of one agent.
#[derive(Debug, Clone, PartialEq)]
pub(crate) struct AgentQuota {
    /// A read of the agent runs now.
    pub(crate) reading_now: bool,
    /// The reading still good to show, if any.
    pub(crate) reading: Option<Shown>,
}

/// What the daemon knows of one agent's quota.
#[derive(Debug, Default)]
struct AgentState {
    reading: Option<Reading>,
    failures: Failures,
    in_flight: bool,
    /// There was interest at the last tick.
    had_interest: bool,
    /// The read-out must not run until the CLI's version changes (D12).
    locked: Option<Lock>,
}

#[derive(Debug, Default)]
struct Inner {
    /// When a page last asked for a quota.
    asked_at: Option<Timestamp>,
    /// By the agent's name on the command line.
    agents: BTreeMap<&'static str, AgentState>,
}

impl Inner {
    fn agent(&mut self, agent: Agent) -> &mut AgentState {
        self.agents.entry(agent_flag(agent)).or_default()
    }

    fn asked_lately(&self, now: Timestamp) -> bool {
        self.asked_at
            .is_some_and(|at| now.duration_since(at) <= ASKED_WITHIN)
    }

    /// Whether a read of `agent` starts at `now`; when it does, it is marked
    /// as running. `live` says a console of the agent runs on this daemon.
    fn start_if_due(&mut self, agent: Agent, live: bool, now: Timestamp) -> bool {
        let wanted = live || self.asked_lately(now);
        let state = self.agent(agent);
        let interest = match (wanted, state.had_interest) {
            (false, _) => Interest::None,
            (true, true) => Interest::Continued,
            (true, false) => Interest::Returned,
        };
        state.had_interest = wanted;
        let facts = Facts {
            interest,
            last_reading: state.reading.as_ref().map(|r| r.taken_at),
            failures: state.failures,
            in_flight: state.in_flight,
        };
        let start = state.locked.is_none() && schedule::due(now, facts);
        state.in_flight |= start;
        start
    }
}

/// The quota state of this daemon, shared by the tick and the route.
#[derive(Debug, Default)]
pub(crate) struct QuotaState {
    inner: Mutex<Inner>,
    /// Set once by [`QuotaState::attach`]; a state with none keeps nothing on
    /// disk and is always on.
    files: OnceLock<Files>,
}

/// What the daemon store holds for the quota.
#[derive(Debug)]
struct Files {
    store: PathBuf,
    readings: PathBuf,
    setting: Setting,
    version: VersionSource,
}

impl QuotaState {
    fn lock(&self) -> std::sync::MutexGuard<'_, Inner> {
        self.inner.lock().unwrap_or_else(PoisonError::into_inner)
    }

    /// Tie the state to the daemon store `store`: load the readings it holds
    /// and keep them there from now on (D9). Only the first call counts.
    pub(crate) fn attach(&self, store: &Path) {
        self.attach_with(store, VersionSource::installed());
    }

    /// [`QuotaState::attach`], with `version` as the reader of the versions
    /// of the vendor CLIs.
    fn attach_with(&self, store: &Path, version: VersionSource) {
        let files = Files {
            store: store.to_path_buf(),
            readings: store.join(store::FILE),
            setting: Setting::beside(store),
            version,
        };
        let loaded = store::load(&files.readings);
        if self.files.set(files).is_err() {
            return;
        }
        let mut inner = self.lock();
        for (name, reading) in loaded {
            inner.agents.entry(name).or_default().reading = Some(reading);
        }
        for agent in crate::roster::quota_agents() {
            let name = agent_flag(agent);
            inner.agent(agent).locked = lock::load(&lock::file(store, name));
        }
    }

    /// Lift the lock of each of `agents` whose CLI is no longer at the locked
    /// version (D12). The version is read outside the state's lock.
    fn lift_old_locks(&self, agents: &[Agent]) {
        let Some(files) = self.files.get() else {
            return;
        };
        let locked: Vec<(Agent, Lock)> = {
            let mut inner = self.lock();
            let mut locked = Vec::new();
            for &agent in agents {
                locked.extend(inner.agent(agent).locked.clone().map(|l| (agent, l)));
            }
            locked
        };
        for (agent, lock) in locked {
            if lock.holds(files.version.read(agent).as_deref()) {
                continue;
            }
            self.lock().agent(agent).locked = None;
            if let Err(e) = lock::clear(&lock::file(&files.store, agent_flag(agent))) {
                tracing::warn!(error = format!("{e:#}"), "a quota lock was not removed");
            }
        }
    }

    /// Keep the lock a read of `agent` gave; the file survives a restart.
    fn keep_lock(&self, agent: Agent, lock: &Lock) {
        let Some(files) = self.files.get() else {
            return;
        };
        let path = lock::file(&files.store, agent_flag(agent));
        if let Err(e) = lock::save(&path, lock) {
            tracing::warn!(error = format!("{e:#}"), "a quota lock was not stored");
        }
    }

    /// Whether the plan quota is on: the `plan_quota` setting, read now (D21).
    pub(crate) fn enabled(&self) -> bool {
        self.files.get().is_none_or(|f| f.setting.enabled())
    }

    fn save(&self, inner: &Inner) {
        let Some(files) = self.files.get() else {
            return;
        };
        let readings = inner
            .agents
            .iter()
            .filter_map(|(name, s)| s.reading.as_ref().map(|r| (*name, r)));
        if let Err(e) = store::save(&files.readings, readings) {
            tracing::warn!(
                error = format!("{e:#}"),
                "the quota readings were not stored"
            );
        }
    }

    /// A page asked for the quota at `now`: the interest of D4.
    pub(crate) fn asked(&self, now: Timestamp) {
        self.lock().asked_at = Some(now);
    }

    /// Start a read of each of `agents` that is due at `now`, each on a task
    /// of its own. `live` holds the agents with a console on this daemon.
    pub(crate) fn tick(
        self: &Arc<Self>,
        now: Timestamp,
        runner: &Arc<Runner>,
        agents: &[Agent],
        live: &[Agent],
    ) -> Vec<tokio::task::JoinHandle<()>> {
        if !self.enabled() {
            return Vec::new();
        }
        self.lift_old_locks(agents);
        let due: Vec<Agent> = {
            let mut inner = self.lock();
            agents
                .iter()
                .copied()
                .filter(|a| inner.start_if_due(*a, live.contains(a), now))
                .collect()
        };
        due.into_iter()
            .map(|agent| {
                let (state, runner) = (Arc::clone(self), Arc::clone(runner));
                tokio::spawn(async move {
                    let outcome = runner.read(agent_flag(agent)).await;
                    state.record(agent, outcome, Timestamp::now());
                })
            })
            .collect()
    }

    /// Keep what the read of `agent` that ended at `at` gave. A failed read
    /// keeps the last reading and its time (D10).
    /// With the plan quota off, a read that ends is not kept.
    pub(crate) fn record(&self, agent: Agent, outcome: Outcome, at: Timestamp) {
        let enabled = self.enabled();
        let mut inner = self.lock();
        let state = inner.agent(agent);
        state.in_flight = false;
        if !enabled {
            return;
        }
        let limits = match outcome {
            Outcome::Reading(limits) => limits,
            // An agent with no read-out: a reading with no limit shows nothing,
            // and the schedule waits as after a good read.
            Outcome::None => Vec::new(),
            Outcome::Locked { reason, version } => {
                let lock = Lock::new(version, reason, at);
                self.keep_lock(agent, &lock);
                state.locked = Some(lock);
                return;
            }
            Outcome::Failed(_) => {
                state.failures.count = state.failures.count.saturating_add(1);
                state.failures.last_at = Some(at);
                return;
            }
        };
        state.failures = Failures::default();
        state.reading = Some(Reading {
            taken_at: at,
            limits,
        });
        self.save(&inner);
    }

    /// What the route shows of `agent` at `now`.
    pub(crate) fn shown(&self, agent: Agent, now: Timestamp) -> AgentQuota {
        let mut inner = self.lock();
        let state = inner.agent(agent);
        AgentQuota {
            reading_now: state.in_flight,
            reading: state.reading.as_ref().and_then(|r| fold::fold(r, now)),
        }
    }
}

/// Store the plan quota setting of the daemon whose store is `store` (D21).
pub(crate) fn set_enabled(store: &Path, on: bool) -> anyhow::Result<()> {
    Setting::beside(store).set(on)
}

/// The agents with a console on this daemon, from the agent names of its
/// sessions: the interest of a live console (D4).
pub(crate) fn live_agents<'a>(agents: impl IntoIterator<Item = &'a str>) -> Vec<Agent> {
    agents.into_iter().filter_map(Agent::from_query).collect()
}

/// The runner of the daemon whose store holds `registry_path`: `ralphy`
/// through the process spawner. A store with no folder (a test's bare file
/// name) reads nothing.
pub(crate) fn runner_beside(registry_path: &Path) -> Option<Arc<Runner>> {
    let store = registry_path
        .parent()
        .filter(|dir| !dir.as_os_str().is_empty())?;
    Some(Arc::new(Runner {
        spawner: Arc::new(ProcessSpawner),
        exe: ralphy_exe(),
        store: store.to_path_buf(),
    }))
}

impl QuotaState {
    /// [`QuotaState::tick`] for the agents with a quota, with `live` the
    /// agents that have a console on this daemon.
    pub(crate) fn tick_due(
        self: &Arc<Self>,
        now: Timestamp,
        runner: &Arc<Runner>,
        live: &[Agent],
    ) -> Vec<tokio::task::JoinHandle<()>> {
        self.tick(now, runner, &crate::roster::quota_agents(), live)
    }
}

/// Tick every [`TICK`] until the daemon stops. A read runs on a task of its
/// own, so a tick never waits for one.
pub(crate) async fn tick_until_stopped(
    state: Arc<QuotaState>,
    runner: Arc<Runner>,
    sessions: Arc<SessionManager>,
    mut shutdown: tokio::sync::watch::Receiver<bool>,
) {
    let mut interval = tokio::time::interval(TICK);
    loop {
        tokio::select! {
            _ = shutdown.changed() => break,
            _ = interval.tick() => {}
        }
        let sessions = sessions.list();
        let live = live_agents(sessions.iter().map(|s| s.agent.as_str()));
        drop(state.tick_due(Timestamp::now(), &runner, &live));
    }
}

#[cfg(test)]
mod tests;
