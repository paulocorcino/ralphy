//! One read per key at a time, shared by every caller of that key, with the
//! value kept for a time-to-live. A failed read is never kept (#1260).

use std::collections::HashMap;
use std::fmt;
use std::future::Future;
use std::hash::Hash;
use std::panic::AssertUnwindSafe;
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{Arc, Mutex, MutexGuard, PoisonError};
use std::time::Duration;

use futures_util::future::{BoxFuture, FutureExt, Shared};
use tokio::time::Instant;

/// The error of a shared read, kept as text so that every waiter gets a copy.
#[derive(Debug, Clone, thiserror::Error)]
#[error("{0}")]
pub(crate) struct FlightError(String);

type SharedRead<V> = Shared<BoxFuture<'static, Result<V, FlightError>>>;

type Slots<K, V> = Arc<Mutex<HashMap<K, Slot<V>>>>;

enum Slot<V> {
    Flying { flight: u64, read: SharedRead<V> },
    Kept { value: V, until: Instant },
}

enum Joined<V> {
    Kept(V),
    Flying(SharedRead<V>),
}

/// Lets the callers of one key share one read, and keeps its value for a time-to-live.
pub(crate) struct SingleFlight<K, V> {
    ttl: Duration,
    slots: Slots<K, V>,
    reads: AtomicU64,
}

impl<K, V> fmt::Debug for SingleFlight<K, V> {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("SingleFlight")
            .field("ttl", &self.ttl)
            .field("reads", &self.reads)
            .finish_non_exhaustive()
    }
}

impl<K, V> SingleFlight<K, V>
where
    K: Eq + Hash + Clone + Send + 'static,
    V: Clone + Send + Sync + 'static,
{
    pub(crate) fn new(ttl: Duration) -> Self {
        Self {
            ttl,
            slots: Arc::default(),
            reads: AtomicU64::new(0),
        }
    }

    /// The value of `key`: the kept one, the one being read, or a new read by `read`.
    /// The read runs as its own task, so a caller that drops its future does not
    /// cancel it for the other callers. `read` runs under the slot lock: it only
    /// builds the future and must not call this flight.
    pub(crate) async fn get<F, Fut>(&self, key: K, read: F) -> Result<V, FlightError>
    where
        F: FnOnce() -> Fut,
        Fut: Future<Output = anyhow::Result<V>> + Send + 'static,
    {
        match self.join_or_start(key, read) {
            Joined::Kept(value) => Ok(value),
            Joined::Flying(read) => read.await,
        }
    }

    /// The value of `key` when it is kept or being read; never starts a read.
    /// `None` too when the read in flight fails: the caller that started it gets the error.
    pub(crate) async fn get_if_read(&self, key: &K) -> Option<V> {
        let joined = joined(&mut lock(&self.slots), key)?;
        match joined {
            Joined::Kept(value) => Some(value),
            // The error is the starter's to report: this caller only asked for a value.
            Joined::Flying(read) => read.await.ok(),
        }
    }

    /// Ends the kept value of `key` early; a read in flight is not kept when it ends.
    pub(crate) fn forget(&self, key: &K) {
        lock(&self.slots).remove(key);
    }

    /// Ends the kept value of `key`, and leaves a read in flight for the next caller to share.
    pub(crate) fn forget_kept(&self, key: &K) {
        self.forget_kept_if(key, |_| true);
    }

    /// The same, for a kept value that `is_old`. It runs under the slot lock.
    pub(crate) fn forget_kept_if(&self, key: &K, is_old: impl FnOnce(&V) -> bool) {
        let mut slots = lock(&self.slots);
        if matches!(slots.get(key), Some(Slot::Kept { value, .. }) if is_old(value)) {
            slots.remove(key);
        }
    }

    /// Ends every kept value early, as [`Self::forget`] does for one key.
    pub(crate) fn forget_all(&self) {
        lock(&self.slots).clear();
    }

    /// How many reads this helper has started.
    #[cfg_attr(not(test), expect(dead_code, reason = "only the tests count reads"))]
    pub(crate) fn reads_started(&self) -> u64 {
        self.reads.load(Ordering::Relaxed)
    }

    /// How many slots the helper holds.
    #[cfg(test)]
    fn slot_count(&self) -> usize {
        lock(&self.slots).len()
    }

    fn join_or_start<F, Fut>(&self, key: K, read: F) -> Joined<V>
    where
        F: FnOnce() -> Fut,
        Fut: Future<Output = anyhow::Result<V>> + Send + 'static,
    {
        let mut slots = lock(&self.slots);
        if let Some(joined) = joined(&mut slots, &key) {
            return joined;
        }
        let flight = self.reads.fetch_add(1, Ordering::Relaxed) + 1;
        let shared = self.spawn_read(key.clone(), flight, read());
        slots.insert(
            key,
            Slot::Flying {
                flight,
                read: shared.clone(),
            },
        );
        Joined::Flying(shared)
    }

    fn spawn_read<Fut>(&self, key: K, flight: u64, read: Fut) -> SharedRead<V>
    where
        Fut: Future<Output = anyhow::Result<V>> + Send + 'static,
    {
        let ttl = self.ttl;
        let task_slots = Arc::clone(&self.slots);
        let task_key = key.clone();
        let task = tokio::spawn(async move {
            let result = match AssertUnwindSafe(read).catch_unwind().await {
                Ok(read) => read.map_err(|err| FlightError(format!("{err:#}"))),
                Err(_) => Err(FlightError("the shared read panicked".to_owned())),
            };
            settle(&task_slots, &task_key, flight, &result, ttl);
            result
        });
        let slots = Arc::clone(&self.slots);
        async move {
            let result = match task.await {
                Ok(result) => result,
                Err(err) => Err(FlightError(format!("the shared read stopped: {err}"))),
            };
            settle(&slots, &key, flight, &result, ttl);
            result
        }
        .boxed()
        .shared()
    }
}

/// The kept value or the read in flight of `key`, once the expired kept values are dropped.
fn joined<K: Eq + Hash, V: Clone>(slots: &mut HashMap<K, Slot<V>>, key: &K) -> Option<Joined<V>> {
    let now = Instant::now();
    slots.retain(|_, slot| !matches!(slot, Slot::Kept { until, .. } if now >= *until));
    match slots.get(key)? {
        Slot::Kept { value, .. } => Some(Joined::Kept(value.clone())),
        Slot::Flying { read, .. } => Some(Joined::Flying(read.clone())),
    }
}

/// Turns the slot of `flight` into its kept value, or removes it when the read failed.
/// A slot that `forget` removed, or that a later flight owns, stays as it is.
fn settle<K: Eq + Hash, V: Clone>(
    slots: &Mutex<HashMap<K, Slot<V>>>,
    key: &K,
    flight: u64,
    result: &Result<V, FlightError>,
    ttl: Duration,
) {
    let mut slots = lock(slots);
    let Some(slot) = slots.get_mut(key) else {
        return;
    };
    if !matches!(slot, Slot::Flying { flight: owner, .. } if *owner == flight) {
        return;
    }
    match result {
        Ok(value) if !ttl.is_zero() => {
            *slot = Slot::Kept {
                value: value.clone(),
                until: Instant::now() + ttl,
            }
        }
        Ok(_) | Err(_) => {
            slots.remove(key);
        }
    }
}

fn lock<T>(mutex: &Mutex<T>) -> MutexGuard<'_, T> {
    mutex.lock().unwrap_or_else(PoisonError::into_inner)
}

#[cfg(test)]
mod tests {
    use std::sync::atomic::{AtomicU64, Ordering};
    use std::sync::Arc;
    use std::time::Duration;

    use futures_util::future::{BoxFuture, FutureExt};
    use tokio::sync::Notify;

    use super::SingleFlight;

    const KEY: &str = "usage";

    /// A read that waits for `gate`, then returns its own number: 1 for the first read.
    fn numbered_read(
        count: &Arc<AtomicU64>,
        gate: Option<&Arc<Notify>>,
    ) -> impl FnOnce() -> BoxFuture<'static, anyhow::Result<u64>> {
        let count = Arc::clone(count);
        let gate = gate.map(Arc::clone);
        move || {
            async move {
                if let Some(gate) = gate {
                    gate.notified().await;
                }
                Ok(count.fetch_add(1, Ordering::SeqCst) + 1)
            }
            .boxed()
        }
    }

    fn failing_read(
        gate: &Arc<Notify>,
    ) -> impl FnOnce() -> BoxFuture<'static, anyhow::Result<u64>> {
        let gate = Arc::clone(gate);
        move || {
            async move {
                gate.notified().await;
                anyhow::bail!("the disk is gone")
            }
            .boxed()
        }
    }

    fn broken_read() -> anyhow::Result<u64> {
        panic!("the read broke")
    }

    /// Lets every spawned task run until it waits: paused time moves only when all are idle.
    async fn let_callers_wait() {
        tokio::time::sleep(Duration::from_millis(1)).await;
    }

    #[tokio::test(start_paused = true)]
    async fn concurrent_callers_of_one_key_start_one_read() {
        let flight = Arc::new(SingleFlight::<&str, u64>::new(Duration::from_secs(5)));
        let count = Arc::new(AtomicU64::new(0));
        let gate = Arc::new(Notify::new());
        let callers: Vec<_> = (0..5)
            .map(|_| {
                let flight = Arc::clone(&flight);
                let read = numbered_read(&count, Some(&gate));
                tokio::spawn(async move { flight.get(KEY, read).await })
            })
            .collect();
        let_callers_wait().await;
        gate.notify_waiters();
        for caller in callers {
            assert_eq!(caller.await.unwrap().unwrap(), 1);
        }
        assert_eq!(flight.reads_started(), 1);
    }

    #[tokio::test(start_paused = true)]
    async fn a_failed_read_is_not_kept() {
        let flight = Arc::new(SingleFlight::<&str, u64>::new(Duration::from_secs(5)));
        let gate = Arc::new(Notify::new());
        let callers: Vec<_> = (0..2)
            .map(|_| {
                let flight = Arc::clone(&flight);
                let read = failing_read(&gate);
                tokio::spawn(async move { flight.get(KEY, read).await })
            })
            .collect();
        let_callers_wait().await;
        gate.notify_waiters();
        for caller in callers {
            let err = caller.await.unwrap().unwrap_err();
            assert_eq!(err.to_string(), "the disk is gone");
        }
        let count = Arc::new(AtomicU64::new(1));
        assert_eq!(
            flight.get(KEY, numbered_read(&count, None)).await.unwrap(),
            2
        );
        assert_eq!(flight.reads_started(), 2);
    }

    #[tokio::test(start_paused = true)]
    async fn a_read_after_the_ttl_starts_a_new_one() {
        let flight = SingleFlight::<&str, u64>::new(Duration::from_secs(5));
        let count = Arc::new(AtomicU64::new(0));
        assert_eq!(
            flight.get(KEY, numbered_read(&count, None)).await.unwrap(),
            1
        );
        tokio::time::advance(Duration::from_secs(4)).await;
        assert_eq!(
            flight.get(KEY, numbered_read(&count, None)).await.unwrap(),
            1
        );
        assert_eq!(flight.reads_started(), 1);
        tokio::time::advance(Duration::from_secs(2)).await;
        assert_eq!(
            flight.get(KEY, numbered_read(&count, None)).await.unwrap(),
            2
        );
        assert_eq!(flight.reads_started(), 2);
    }

    #[tokio::test(start_paused = true)]
    async fn forget_ends_the_kept_value_early() {
        let flight = SingleFlight::<&str, u64>::new(Duration::from_secs(5));
        let count = Arc::new(AtomicU64::new(0));
        assert_eq!(
            flight.get(KEY, numbered_read(&count, None)).await.unwrap(),
            1
        );
        flight.forget(&KEY);
        tokio::time::advance(Duration::from_secs(1)).await;
        assert_eq!(
            flight.get(KEY, numbered_read(&count, None)).await.unwrap(),
            2
        );
        assert_eq!(flight.reads_started(), 2);
    }

    #[tokio::test(start_paused = true)]
    async fn a_zero_ttl_keeps_nothing_after_the_read() {
        let flight = SingleFlight::<&str, u64>::new(Duration::ZERO);
        let count = Arc::new(AtomicU64::new(0));
        assert_eq!(
            flight.get(KEY, numbered_read(&count, None)).await.unwrap(),
            1
        );
        assert_eq!(
            flight.get(KEY, numbered_read(&count, None)).await.unwrap(),
            2
        );
        assert_eq!(flight.reads_started(), 2);
        assert_eq!(flight.slot_count(), 0);
    }

    #[tokio::test(start_paused = true)]
    async fn an_expired_kept_slot_of_another_key_is_dropped() {
        let flight = SingleFlight::<&str, u64>::new(Duration::from_secs(5));
        let count = Arc::new(AtomicU64::new(0));
        flight.get("a", numbered_read(&count, None)).await.unwrap();
        tokio::time::advance(Duration::from_secs(6)).await;
        flight.get("b", numbered_read(&count, None)).await.unwrap();
        assert_eq!(flight.slot_count(), 1);
    }

    #[tokio::test(start_paused = true)]
    async fn a_dropped_caller_does_not_cancel_the_shared_read() {
        let flight = Arc::new(SingleFlight::<&str, u64>::new(Duration::from_secs(5)));
        let count = Arc::new(AtomicU64::new(0));
        let gate = Arc::new(Notify::new());
        let first = flight.get(KEY, numbered_read(&count, Some(&gate)));
        let timed_out = tokio::time::timeout(Duration::from_millis(1), first).await;
        assert!(
            timed_out.is_err(),
            "the first caller must be dropped mid-read"
        );
        gate.notify_waiters();
        let_callers_wait().await;
        assert_eq!(
            count.load(Ordering::SeqCst),
            1,
            "the read ran with no caller"
        );
        let kept = flight.get(KEY, numbered_read(&count, None)).await;
        assert_eq!(kept.unwrap(), 1);
        assert_eq!(flight.reads_started(), 1);
    }

    #[tokio::test(start_paused = true)]
    async fn get_if_read_never_starts_a_read() {
        let flight = Arc::new(SingleFlight::<&str, u64>::new(Duration::from_secs(5)));
        assert_eq!(flight.get_if_read(&KEY).await, None);
        assert_eq!(flight.reads_started(), 0);
        let count = Arc::new(AtomicU64::new(0));
        let gate = Arc::new(Notify::new());
        let reader = {
            let flight = Arc::clone(&flight);
            let read = numbered_read(&count, Some(&gate));
            tokio::spawn(async move { flight.get(KEY, read).await })
        };
        let_callers_wait().await;
        let waiter = {
            let flight = Arc::clone(&flight);
            tokio::spawn(async move { flight.get_if_read(&KEY).await })
        };
        let_callers_wait().await;
        gate.notify_waiters();
        assert_eq!(reader.await.unwrap().unwrap(), 1);
        assert_eq!(
            waiter.await.unwrap(),
            Some(1),
            "it waits for the read in flight"
        );
        assert_eq!(
            flight.get_if_read(&KEY).await,
            Some(1),
            "it returns the kept value"
        );
        assert_eq!(flight.reads_started(), 1);
    }

    #[tokio::test(start_paused = true)]
    async fn a_panicking_read_with_no_waiter_leaves_no_failure_for_the_next_caller() {
        let flight = SingleFlight::<&str, u64>::new(Duration::from_secs(5));
        let gate = Arc::new(Notify::new());
        let panicking = {
            let gate = Arc::clone(&gate);
            move || {
                async move {
                    gate.notified().await;
                    broken_read()
                }
                .boxed()
            }
        };
        let first = flight.get(KEY, panicking);
        let timed_out = tokio::time::timeout(Duration::from_millis(1), first).await;
        assert!(timed_out.is_err(), "the first caller must be dropped");
        gate.notify_waiters();
        let_callers_wait().await;
        let count = Arc::new(AtomicU64::new(0));
        let next = flight.get(KEY, numbered_read(&count, None)).await;
        assert_eq!(next.unwrap(), 1);
        assert_eq!(flight.reads_started(), 2);
    }
}
