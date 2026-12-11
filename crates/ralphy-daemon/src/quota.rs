//! The **plan quota** of this daemon's agents (ADR-0098 D2, D4, D5, D8): the
//! last **quota reading** of each agent, the interest that makes a read due,
//! and the tick that starts the due reads. A read is a `ralphy quota read`
//! child ([`runner`]); the route answers what [`fold`] makes of a reading and
//! never waits for a read.

mod fold;
mod reading;
mod runner;
mod schedule;

use std::collections::BTreeMap;
use std::sync::{Arc, Mutex, PoisonError};
use std::time::Duration;

use jiff::{SignedDuration, Timestamp};

use crate::dispatch::agent_flag;
use crate::session::Agent;
pub(crate) use fold::{Reading, Shown};
pub(crate) use runner::{Outcome, Runner};
use schedule::{Facts, Failures, Interest};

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
        let start = schedule::due(now, facts);
        state.in_flight |= start;
        start
    }
}

/// The quota state of this daemon, shared by the tick and the route.
#[derive(Debug, Default)]
pub(crate) struct QuotaState {
    inner: Mutex<Inner>,
}

impl QuotaState {
    fn lock(&self) -> std::sync::MutexGuard<'_, Inner> {
        self.inner.lock().unwrap_or_else(PoisonError::into_inner)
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
    pub(crate) fn record(&self, agent: Agent, outcome: Outcome, at: Timestamp) {
        let mut inner = self.lock();
        let state = inner.agent(agent);
        state.in_flight = false;
        let limits = match outcome {
            Outcome::Reading(limits) => limits,
            // An agent with no read-out: a reading with no limit shows nothing,
            // and the schedule waits as after a good read.
            Outcome::None => Vec::new(),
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

#[cfg(test)]
mod tests;
