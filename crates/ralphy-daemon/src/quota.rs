//! The **plan quota** of this daemon's agents (ADR-0098 D2, D4, D5, D8): the
//! last **quota reading** of each agent, the interest that makes a read due,
//! and the tick that starts the due reads. A read is a `ralphy quota read`
//! child ([`runner`]); the route answers what [`fold`] makes of a reading and
//! never waits for a read.

mod fold;
mod lock;
mod reading;
pub(crate) mod refusal;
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
use reading::Limit;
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
    /// When a reading first showed the window of the last one; a refusal
    /// before it was of another window or account.
    window_from: Option<Timestamp>,
}

impl AgentState {
    /// Keep `limits`, read at `at`. A refusal stays while the reset times do.
    fn keep(&mut self, limits: Vec<Limit>, at: Timestamp) {
        let same = |old: &Reading| {
            let resets = |limits: &[Limit]| limits.iter().map(|l| l.resets_at).collect::<Vec<_>>();
            resets(&old.limits) == resets(&limits)
        };
        let refused = match self.reading.as_ref() {
            Some(old) if same(old) => old.refused,
            Some(_) => {
                self.window_from = Some(at);
                None
            }
            None => None,
        };
        self.reading = Some(Reading {
            taken_at: at,
            limits,
            refused,
        });
    }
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

    /// Lift the lock of `agent` when its CLI is no longer at the locked
    /// version (D12). The version is read on a blocking thread, outside the
    /// state's lock.
    async fn lift_if_old(&self, agent: Agent) {
        let Some(files) = self.files.get() else {
            return;
        };
        let Some(lock) = self.lock().agent(agent).locked.clone() else {
            return;
        };
        let current = read_version(&files.version, agent).await;
        if lock.holds(current.as_deref()) {
            return;
        }
        self.lock().agent(agent).locked = None;
        if let Err(e) = lock::clear(&lock::file(&files.store, agent_flag(agent))) {
            tracing::warn!(error = format!("{e:#}"), "a quota lock was not removed");
        }
    }

    /// `outcome`, with the version of a lock that names none filled from the
    /// daemon's own read, so the lock does not lift on the first version read.
    async fn named_version(&self, agent: Agent, outcome: Outcome) -> Outcome {
        match (outcome, self.files.get()) {
            (
                Outcome::Locked {
                    reason,
                    version: None,
                },
                Some(files),
            ) => Outcome::Locked {
                reason,
                version: read_version(&files.version, agent).await,
            },
            (outcome, _) => outcome,
        }
    }

    /// Run the read of `agent` and keep what it gives.
    async fn read_and_record(self: Arc<Self>, agent: Agent, runner: Arc<Runner>) {
        let outcome = runner.read(agent_flag(agent)).await;
        let outcome = self.named_version(agent, outcome).await;
        self.record(agent, outcome, Timestamp::now());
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
        let (locked, free): (Vec<Agent>, Vec<Agent>) = {
            let mut inner = self.lock();
            agents
                .iter()
                .copied()
                .partition(|a| inner.agent(*a).locked.is_some())
        };
        let due: Vec<Agent> = {
            let mut inner = self.lock();
            free.into_iter()
                .filter(|a| inner.start_if_due(*a, live.contains(a), now))
                .collect()
        };
        let mut tasks: Vec<_> = due
            .into_iter()
            .map(|agent| tokio::spawn(Arc::clone(self).read_and_record(agent, Arc::clone(runner))))
            .collect();
        tasks.extend(locked.into_iter().map(|agent| {
            let (state, runner) = (Arc::clone(self), Arc::clone(runner));
            let wanted = live.contains(&agent);
            tokio::spawn(async move {
                state.lift_if_old(agent).await;
                if state.lock().start_if_due(agent, wanted, now) {
                    state.read_and_record(agent, runner).await;
                }
            })
        }));
        tasks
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
        state.keep(limits, at);
        self.save(&inner);
    }

    /// Keep what the calls of `agent` showed: a refusal wins over the percent
    /// until a later call works.
    pub(crate) fn see_calls(&self, agent: Agent, calls: refusal::Calls) {
        let mut inner = self.lock();
        let state = inner.agent(agent);
        let window_from = state.window_from;
        let Some(reading) = state.reading.as_mut() else {
            return;
        };
        let refused = calls.refusal_after(reading.refused, window_from);
        if refused != reading.refused {
            reading.refused = refused;
            self.save(&inner);
        }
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

/// The version of `agent`'s CLI, read on a blocking thread so a CLI that does
/// not answer holds no task of the runtime. A read that did not run gives none.
async fn read_version(source: &VersionSource, agent: Agent) -> Option<String> {
    let source = source.clone();
    match tokio::task::spawn_blocking(move || source.read(agent)).await {
        Ok(version) => version,
        Err(e) => {
            tracing::warn!(error = %e, "a CLI version was not read");
            None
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
        refusal::look(&state, &sessions);
        let sessions = sessions.list();
        let live = live_agents(sessions.iter().map(|s| s.agent.as_str()));
        drop(state.tick_due(Timestamp::now(), &runner, &live));
    }
}

#[cfg(test)]
mod tests;
