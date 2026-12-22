//! The third rhythm of the registry (ADR-0088 D6): sampling, only while an
//! observer asks for it. Each observer holds the metrics it names on the
//! registry's sampler (ADR-0107 D8), so each metric runs at the smallest
//! interval asked for it.

use std::collections::BTreeSet;
use std::sync::Arc;
use std::time::Duration;

use crate::sampler::{Hold, Sampler};

pub(crate) mod survey;

/// What one sample reads.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub(crate) struct Metrics {
    /// The totals of each container: CPU, I/O and memory.
    pub(crate) totals: bool,
    /// The facts of each process: memory and CPU.
    pub(crate) per_process: bool,
}

/// One metric of the registry's sampler.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
enum RegistryMetric {
    Totals,
    PerProcess,
}

impl Metrics {
    pub(crate) const ALL: Self = Self {
        totals: true,
        per_process: true,
    };

    fn of(due: &BTreeSet<RegistryMetric>) -> Self {
        Self {
            totals: due.contains(&RegistryMetric::Totals),
            per_process: due.contains(&RegistryMetric::PerProcess),
        }
    }

    fn named(self) -> impl Iterator<Item = RegistryMetric> {
        [
            (self.totals, RegistryMetric::Totals),
            (self.per_process, RegistryMetric::PerProcess),
        ]
        .into_iter()
        .filter_map(|(named, metric)| named.then_some(metric))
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

/// The observers of one registry, and the sampler they keep running.
pub(crate) struct Observers {
    sampler: Arc<Sampler<RegistryMetric>>,
}

/// Keeps its observer while it lives.
pub(crate) struct ObserverGuard {
    _holds: Vec<Hold<RegistryMetric>>,
}

impl Observers {
    pub(crate) fn new(sample: SampleFn) -> Arc<Self> {
        let sampler = Sampler::new(Arc::new(move |due: &BTreeSet<RegistryMetric>| {
            sample(Metrics::of(due));
        }));
        Arc::new(Self { sampler })
    }

    /// Adds `observer`; its metrics are sampled until the guard drops. Needs a
    /// tokio runtime; without one, no sample is taken.
    pub(crate) fn acquire(self: &Arc<Self>, observer: Observer) -> ObserverGuard {
        let holds = observer
            .metrics
            .named()
            .map(|metric| self.sampler.hold(metric, observer.every))
            .collect();
        ObserverGuard { _holds: holds }
    }

    /// The smallest interval held and the metrics held; `None` with no hold.
    #[cfg(test)]
    pub(crate) fn running(&self) -> Option<Observer> {
        let held = self.sampler.held();
        let every = held.values().copied().min()?;
        let metrics = Metrics::of(&held.into_keys().collect());
        Some(Observer { every, metrics })
    }
}
