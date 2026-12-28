//! The sampler of one owner (ADR-0107 D8): a reader holds a metric at an
//! interval, and each metric is read at the smallest interval held for it.
//! One task per instance runs while a hold lives; the metrics due at one
//! instant are read in one call.

use std::collections::{BTreeMap, BTreeSet};
use std::sync::{Arc, Mutex, PoisonError};
use std::time::Duration;

use tokio::sync::Notify;
use tokio::time::Instant;

/// The work of one read, given the metrics due.
pub(crate) type SampleFn<M> = Arc<dyn Fn(&BTreeSet<M>) + Send + Sync>;

struct State<M> {
    next_key: u64,
    /// Each hold: its metric and its interval.
    holds: BTreeMap<u64, (M, Duration)>,
    /// When each held metric was last due, or first held.
    anchors: BTreeMap<M, Instant>,
    task: Option<tokio::task::AbortHandle>,
}

/// The holds of one owner, and the task that reads them.
pub(crate) struct Sampler<M> {
    sample: SampleFn<M>,
    changed: Notify,
    state: Mutex<State<M>>,
}

/// Keeps its metric read at its interval while it lives.
pub(crate) struct Hold<M: Copy + Ord + Send + Sync + 'static> {
    sampler: Arc<Sampler<M>>,
    key: u64,
}

impl<M: Copy + Ord + Send + Sync + 'static> Drop for Hold<M> {
    fn drop(&mut self) {
        self.sampler.release(self.key);
    }
}

impl<M: Copy + Ord + Send + Sync + 'static> Sampler<M> {
    pub(crate) fn new(sample: SampleFn<M>) -> Arc<Self> {
        Arc::new(Self {
            sample,
            changed: Notify::new(),
            state: Mutex::new(State {
                next_key: 0,
                holds: BTreeMap::new(),
                anchors: BTreeMap::new(),
                task: None,
            }),
        })
    }

    /// Reads `metric` every `every` until the hold drops; the first read
    /// comes one interval from now. Needs a tokio runtime; without one,
    /// nothing is read.
    pub(crate) fn hold(self: &Arc<Self>, metric: M, every: Duration) -> Hold<M> {
        Hold {
            sampler: Arc::clone(self),
            key: self.add(metric, every),
        }
    }

    /// Reads `metric` every `every` for the life of the sampler.
    pub(crate) fn hold_forever(self: &Arc<Self>, metric: M, every: Duration) {
        self.add(metric, every);
    }

    /// Reads `metric` once now, off the caller's thread; its intervals do not
    /// change. Without a tokio runtime, nothing is read.
    pub(crate) fn read_now(self: &Arc<Self>, metric: M) {
        if let Ok(runtime) = tokio::runtime::Handle::try_current() {
            let sampler = Arc::clone(self);
            runtime.spawn(async move { sampler.read(BTreeSet::from([metric])).await });
        }
    }

    /// The smallest interval held for each metric.
    #[cfg(test)]
    pub(crate) fn held(&self) -> BTreeMap<M, Duration> {
        smallest_intervals(&self.lock().holds)
    }

    fn add(self: &Arc<Self>, metric: M, every: Duration) -> u64 {
        let mut state = self.lock();
        let key = state.next_key;
        state.next_key += 1;
        state.holds.insert(key, (metric, every));
        state.anchors.entry(metric).or_insert_with(Instant::now);
        if state.task.is_none() {
            state.task = self.start();
        }
        self.changed.notify_one();
        key
    }

    fn release(&self, key: u64) {
        let mut state = self.lock();
        let Some((metric, _)) = state.holds.remove(&key) else {
            return;
        };
        if !state.holds.values().any(|(held, _)| *held == metric) {
            state.anchors.remove(&metric);
        }
        if state.holds.is_empty() {
            if let Some(task) = state.task.take() {
                task.abort();
            }
        }
        self.changed.notify_one();
    }

    fn start(self: &Arc<Self>) -> Option<tokio::task::AbortHandle> {
        let Ok(runtime) = tokio::runtime::Handle::try_current() else {
            tracing::warn!("no runtime: nothing is sampled");
            return None;
        };
        let task = runtime.spawn(Arc::clone(self).run());
        Some(task.abort_handle())
    }

    async fn run(self: Arc<Self>) {
        loop {
            let changed = self.changed.notified();
            let Some(wake) = self.next_due() else {
                return;
            };
            tokio::select! {
                () = tokio::time::sleep_until(wake) => {}
                () = changed => continue,
            }
            let due = self.take_due(Instant::now());
            if due.is_empty() {
                continue;
            }
            self.read(due).await;
        }
    }

    async fn read(&self, due: BTreeSet<M>) {
        let sample = Arc::clone(&self.sample);
        let read = tokio::task::spawn_blocking(move || sample(&due));
        if let Err(e) = read.await {
            tracing::warn!(error = %e, "a sample failed");
        }
    }

    /// The earliest instant a held metric is due; `None` with no hold.
    fn next_due(&self) -> Option<Instant> {
        let state = self.lock();
        smallest_intervals(&state.holds)
            .into_iter()
            .filter_map(|(metric, every)| Some(*state.anchors.get(&metric)? + every))
            .min()
    }

    /// The metrics due at `now`, each planned one interval on. A metric that
    /// missed an interval is planned from `now`.
    fn take_due(&self, now: Instant) -> BTreeSet<M> {
        let mut state = self.lock();
        let mut due = BTreeSet::new();
        for (metric, every) in smallest_intervals(&state.holds) {
            let Some(anchor) = state.anchors.get_mut(&metric) else {
                continue;
            };
            let next = *anchor + every;
            if next <= now {
                *anchor = if next + every <= now { now } else { next };
                due.insert(metric);
            }
        }
        due
    }

    fn lock(&self) -> std::sync::MutexGuard<'_, State<M>> {
        self.state.lock().unwrap_or_else(PoisonError::into_inner)
    }
}

fn smallest_intervals<M: Copy + Ord>(
    holds: &BTreeMap<u64, (M, Duration)>,
) -> BTreeMap<M, Duration> {
    let mut smallest = BTreeMap::new();
    for &(metric, every) in holds.values() {
        smallest
            .entry(metric)
            .and_modify(|held: &mut Duration| *held = (*held).min(every))
            .or_insert(every);
    }
    smallest
}

#[cfg(test)]
mod tests;
