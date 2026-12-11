//! The peer tree poller: the long poll a tree connection runs against
//! a peer daemon for a repo that lives there (ADR-0052 §2).

use std::sync::Arc;
use std::time::Duration;

use crate::peer;

mod poll_loop;
mod reply;

pub(crate) use poll_loop::{close_peer_tree_poller, spawn_peer_tree_poller, PolledRepo};

/// The watch set one peer poller asks about, shared with the pollers that
/// own it. The three fields are one fact — which dirs this
/// subscription wants nudges for — and they move together, which is why the bell
/// lives here beside them rather than being remembered to ring.
#[derive(Clone)]
pub(crate) struct PeerWatchSet {
    pub(crate) paths: Arc<std::sync::Mutex<std::collections::BTreeSet<String>>>,
    pub(crate) runs: Arc<std::sync::atomic::AtomicBool>,
    /// Rung whenever the set moves, so the poll in flight — which names the OLD
    /// set — is abandoned and re-posted with the new one.
    pub(crate) changed: Arc<tokio::sync::Notify>,
}

impl PeerWatchSet {
    /// Seeded with the dir that caused the poller to exist. Seeding BEFORE the
    /// task starts is load-bearing: a first poll with an empty set is answered at
    /// once, and a fast empty answer is what the pacing exists to prevent.
    pub(crate) fn new(rel: &str, runs: bool) -> Self {
        Self {
            paths: Arc::new(std::sync::Mutex::new(std::collections::BTreeSet::from([
                rel.to_owned(),
            ]))),
            runs: Arc::new(std::sync::atomic::AtomicBool::new(runs)),
            changed: Arc::new(tokio::sync::Notify::new()),
        }
    }

    fn lock(&self) -> std::sync::MutexGuard<'_, std::collections::BTreeSet<String>> {
        self.paths
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner)
    }

    pub(crate) fn snapshot(&self) -> Vec<String> {
        self.lock().iter().cloned().collect()
    }

    pub(crate) fn runs(&self) -> bool {
        self.runs.load(std::sync::atomic::Ordering::Relaxed)
    }

    /// Add `rel` (and optionally raise the runs flag), ringing the bell if either
    /// actually moved.
    pub(crate) fn add(&self, rel: &str, runs: bool) {
        let added = self.lock().insert(rel.to_owned());
        if runs {
            self.runs.store(true, std::sync::atomic::Ordering::Relaxed);
        }
        if added || runs {
            self.changed.notify_one();
        }
    }

    /// Make the set `rels` and the runs flag `runs`, ringing the bell if either
    /// actually moved.
    pub(super) fn replace(&self, rels: std::collections::BTreeSet<String>, runs: bool) {
        let moved = {
            let mut paths = self.lock();
            let moved = *paths != rels;
            *paths = rels;
            moved
        };
        let ran = self.runs.swap(runs, std::sync::atomic::Ordering::Relaxed);
        if moved || ran != runs {
            self.changed.notify_one();
        }
    }
}

/// A watcher of a peer poller: its id, and the repo reference its connection
/// names the repo by.
pub(crate) type NudgeKey = (u64, String);

/// Where a peer poller hands the dirs the peer names: one sender per watcher,
/// each sent `(repo reference, dir)`.
#[derive(Clone, Default)]
pub(crate) struct PeerNudges(
    Arc<std::sync::Mutex<std::collections::BTreeMap<NudgeKey, NudgeSender>>>,
);

type NudgeSender = tokio::sync::mpsc::UnboundedSender<(String, String)>;

impl PeerNudges {
    fn lock(&self) -> std::sync::MutexGuard<'_, std::collections::BTreeMap<NudgeKey, NudgeSender>> {
        self.0
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner)
    }

    pub(crate) fn join(&self, key: NudgeKey, tx: NudgeSender) {
        self.lock().insert(key, tx);
    }

    pub(crate) fn leave(&self, key: &NudgeKey) {
        self.lock().remove(key);
    }

    /// Hand each dir to every watcher, dropping a watcher whose connection is
    /// gone. False once no watcher is left, which ends the poller.
    pub(crate) fn send(&self, dirs: &[String]) -> bool {
        let mut senders = self.lock();
        senders.retain(|(_, repo_ref), tx| {
            dirs.iter()
                .all(|dir| tx.send((repo_ref.clone(), dir.clone())).is_ok())
        });
        !senders.is_empty()
    }
}

pub(crate) struct PeerTreePoller {
    pub(crate) task: tokio::task::JoinHandle<()>,
    pub(crate) set: PeerWatchSet,
    pub(crate) peer: peer::PeerDescriptor,
    pub(crate) sub: String,
}

/// The pause after a peer poll that came back with nothing. A poll is supposed
/// to hold for its 25 s window, so this is normally invisible — it exists for the
/// case where the peer answers at once, because the transport opens a FRESH TCP
/// connection per poll (ADR-0052 §2) and an unpaced loop then spends the host's
/// ephemeral ports at line rate. That is what took the workbench's file tree down
/// against the WSL peer on 2026-09-01: ~14k sockets in `TIME_WAIT` out of a
/// 16k-port pool, and every relayed `tree.list` failing with "address already in
/// use". Shorter than the watcher's own 300 ms debounce, so it costs no latency
/// the operator could see.
pub(crate) const PEER_POLL_QUIET_PAUSE: Duration = Duration::from_millis(250);

/// The pause after a poll that could not be honoured — unreachable peer, non-200,
/// or a body that is not a poll result. A human cadence for something no amount
/// of hurry fixes.
pub(crate) const PEER_POLL_BACKOFF: Duration = Duration::from_secs(3);

/// How long the peer is asked to hold a poll open. The peer clamps it to its own
/// maximum, so this is a request, not a promise.
pub(crate) const PEER_POLL_WINDOW_MS: u64 = 25_000;

/// How long to wait for that poll's ANSWER — the window plus room for the peer's
/// own work before and after the wait.
///
/// The margin is measured, not guessed. A peer holding a punctual 25 000 ms wait
/// answered the client 27.7 s later: its poll route sweeps expired subscriptions
/// first, and dropping the last one tears down a `notify` debouncer (a thread
/// join) before the wait even starts. With a deadline of 27 s that missed by
/// 800 ms — so EVERY poll failed, the poller sat on its backoff, and no
/// `tree.dirty` ever reached the browser. A file created on the peer simply
/// never appeared (2026-09-01).
///
/// Slack is cheap here and a tight budget is not: a peer that is actually gone
/// fails at CONNECT within [`peer::client::PEER_CONNECT_TIMEOUT`], so this deadline is
/// only ever spent on a peer that accepted the request and went quiet.
pub(crate) const PEER_POLL_DEADLINE: Duration = Duration::from_secs(40);

/// What one peer poll produced, and therefore how long to wait before the next.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum PollCycle {
    /// The peer named changed dirs. Re-poll at once — something is moving, and
    /// the watcher's debounce already bounds how fast that can repeat.
    Changed,
    /// A well-formed answer carrying no change.
    Quiet,
    /// The peer answered 200 with something that is not a poll result (an error
    /// body, or no `dirty` array). Treated as a failure, never as quiet: reading
    /// it as "no changes" is what turned a refused subscription into a hot loop.
    Unreadable,
    /// The peer could not be reached, or answered a non-200.
    Failed,
    /// The watch set moved while the poll was in flight, so the poll in flight is
    /// asking the wrong question. Abandoned and re-posted.
    Restarted,
}

pub(crate) fn next_poll_delay(cycle: PollCycle) -> Duration {
    match cycle {
        PollCycle::Changed => Duration::ZERO,
        // The same short pause as a quiet cycle, doing a second job: a browser
        // opening a project sends its `watch` frames in a burst, and pausing
        // coalesces the burst into ONE re-post instead of one per frame.
        PollCycle::Quiet | PollCycle::Restarted => PEER_POLL_QUIET_PAUSE,
        PollCycle::Unreadable | PollCycle::Failed => PEER_POLL_BACKOFF,
    }
}

/// Whether the whole watch set is owed to the browser. A peer subscription that
/// was restarted or swept during an outage starts empty, so a change made while
/// the peer was unreachable is never in its `dirty` list (#484).
///
/// Its own state, not the failure counter: a `Restarted` cycle resets that
/// counter, and a folder expanded while the peer is down must not cancel the
/// catch-up.
#[derive(Debug, Default)]
pub(crate) struct CatchUp {
    owed: bool,
}

impl CatchUp {
    /// True once, on the first readable answer after an unreadable or failed one.
    pub(crate) fn after(&mut self, cycle: PollCycle) -> bool {
        match cycle {
            PollCycle::Failed | PollCycle::Unreadable => {
                self.owed = true;
                false
            }
            PollCycle::Changed | PollCycle::Quiet => std::mem::take(&mut self.owed),
            PollCycle::Restarted => false,
        }
    }
}
