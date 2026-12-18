//! The third rhythm of the registry (ADR-0088 D6): sampling, only while an
//! observer asks for it. One sampler runs while at least one guard lives, at
//! the smallest interval asked for, with the union of the metrics asked for.

use std::collections::BTreeMap;
use std::sync::{Arc, Mutex, PoisonError};
use std::time::Duration;

pub(crate) mod survey;

/// What one sample reads.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub(crate) struct Metrics {
    /// The totals of each container: CPU, I/O and memory.
    pub(crate) totals: bool,
    /// The facts of each process: memory and CPU.
    pub(crate) per_process: bool,
}

impl Metrics {
    pub(crate) const ALL: Self = Self {
        totals: true,
        per_process: true,
    };

    fn union(self, other: Self) -> Self {
        Self {
            totals: self.totals || other.totals,
            per_process: self.per_process || other.per_process,
        }
    }
}

/// One reader of the samples: how often, and what.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) struct Observer {
    pub(crate) every: Duration,
    pub(crate) metrics: Metrics,
}

/// The work of one sample, given the metrics to read.
pub(crate) type SampleFn = Arc<dyn Fn(Metrics) + Send + Sync>;

#[derive(Default)]
struct State {
    next_key: u64,
    active: BTreeMap<u64, Observer>,
    /// The plan the running sampler follows, and the means to stop it.
    sampler: Option<(Observer, tokio::task::AbortHandle)>,
}

/// The observers of one registry, and the sampler they keep running.
pub(crate) struct Observers {
    sample: SampleFn,
    state: Mutex<State>,
}

/// Keeps its observer while it lives.
pub(crate) struct ObserverGuard {
    observers: Arc<Observers>,
    key: u64,
}

impl Drop for ObserverGuard {
    fn drop(&mut self) {
        let mut state = self.observers.lock();
        state.active.remove(&self.key);
        self.observers.replan(&mut state);
    }
}

impl Observers {
    pub(crate) fn new(sample: SampleFn) -> Arc<Self> {
        Arc::new(Self {
            sample,
            state: Mutex::default(),
        })
    }

    /// Adds `observer`; the sampler follows it until the guard drops. Needs a
    /// tokio runtime; without one, no sample is taken.
    pub(crate) fn acquire(self: &Arc<Self>, observer: Observer) -> ObserverGuard {
        let mut state = self.lock();
        let key = state.next_key;
        state.next_key += 1;
        state.active.insert(key, observer);
        self.replan(&mut state);
        ObserverGuard {
            observers: Arc::clone(self),
            key,
        }
    }

    /// The plan the sampler follows now; `None` while it does not run.
    #[cfg(test)]
    pub(crate) fn running(&self) -> Option<Observer> {
        self.lock().sampler.as_ref().map(|(plan, _)| *plan)
    }

    /// Starts, restarts or stops the sampler to follow the active observers.
    fn replan(&self, state: &mut State) {
        let plan = state.active.values().copied().reduce(|a, b| Observer {
            every: a.every.min(b.every),
            metrics: a.metrics.union(b.metrics),
        });
        if state.sampler.as_ref().map(|(running, _)| *running) == plan {
            return;
        }
        if let Some((_, stop)) = state.sampler.take() {
            stop.abort();
        }
        state.sampler = plan.and_then(|plan| Some((plan, self.start(plan)?)));
    }

    fn start(&self, plan: Observer) -> Option<tokio::task::AbortHandle> {
        let Ok(runtime) = tokio::runtime::Handle::try_current() else {
            tracing::warn!("no runtime: the consoles are not sampled");
            return None;
        };
        let sample = Arc::clone(&self.sample);
        let task = runtime.spawn(async move {
            let mut tick = tokio::time::interval(plan.every);
            tick.set_missed_tick_behavior(tokio::time::MissedTickBehavior::Skip);
            loop {
                tick.tick().await;
                let sample = Arc::clone(&sample);
                let read = tokio::task::spawn_blocking(move || sample(plan.metrics));
                if let Err(e) = read.await {
                    tracing::warn!(error = %e, "a console sample failed");
                }
            }
        });
        Some(task.abort_handle())
    }

    fn lock(&self) -> std::sync::MutexGuard<'_, State> {
        self.state.lock().unwrap_or_else(PoisonError::into_inner)
    }
}
