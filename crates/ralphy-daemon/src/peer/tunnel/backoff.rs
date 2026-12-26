//! The exits of a peer's `ssh` since the peer last answered, and how long the
//! next `ssh` waits because of them.

use std::time::{Duration, Instant};

use super::by_name::{spec_by_name, Attempt};
use super::found::verdict;
use super::{Ensured, Held, State, TunnelSpec};
use crate::peer::askpass::KeyRefused;

/// How long to wait before the next `ssh` after the one before exited with no
/// answer from its peer: the first exit is replaced at once (a short VPN drop),
/// then the wait doubles up to 10 minutes, which is 6 `ssh` an hour.
const WAITS: [Duration; 7] = [
    Duration::ZERO,
    Duration::from_secs(30),
    Duration::from_secs(60),
    Duration::from_secs(120),
    Duration::from_secs(240),
    Duration::from_secs(480),
    LONGEST,
];

/// The last of [`WAITS`], which every later exit waits too.
pub(in crate::peer) const LONGEST: Duration = Duration::from_secs(600);

/// How long the next try waits after a failure that `before` others came before.
pub(in crate::peer) fn wait_after(before: usize) -> Duration {
    WAITS.get(before).copied().unwrap_or(LONGEST)
}

/// The exits of a peer's `ssh` since the peer last answered: the spec they
/// ran, how many, when the next `ssh` may start, and the first attempt of a
/// pair whose other attempt has not run yet, with its last line.
pub(super) struct Failing {
    spec: TunnelSpec,
    exits: usize,
    next_at: Instant,
    pair: Option<(Attempt, Option<String>)>,
}

impl Failing {
    /// The attempt that failed first in the open pair.
    pub(super) fn half_tried(&self) -> Option<Attempt> {
        self.pair.as_ref().map(|(attempt, _)| *attempt)
    }
}

/// What an `ssh` that exited was: the address it dialled, whether its peer
/// answered through it, its last line, and why it could not use the peer key.
struct Exit {
    attempt: Attempt,
    answered: bool,
    said: Option<String>,
    key_refused: Option<KeyRefused>,
}

/// An `ssh` that exited by itself: count its exit, log it, and keep what it
/// said last, which is why.
pub(super) fn record_exit(
    state: &mut State,
    daemon_id: &str,
    spec: &TunnelSpec,
    now: Instant,
    exited: Held,
) {
    let Held {
        spec: ran,
        said: words,
        attempt,
        answered,
        ticket,
        ..
    } = exited;
    let said = words.settle();
    let exit = Exit {
        attempt,
        answered,
        key_refused: ticket.and_then(|ticket| ticket.key_refused(said.as_deref())),
        said,
    };
    state.key_refused(daemon_id, exit.key_refused);
    // The exit of an edited host's old `ssh` is not counted: the
    // new spec starts now.
    let wait = if ran != *spec {
        state.failing.remove(daemon_id);
        state.edited(daemon_id);
        Duration::ZERO
    } else if state.opens_pair(daemon_id, spec, now, &exit) {
        Duration::ZERO
    } else {
        state.exited(daemon_id, spec, now)
    };
    log_close(
        daemon_id,
        wait,
        exit.said.as_ref(),
        state.last_said.get(daemon_id),
    );
    match exit.said {
        Some(line) => state.last_said.insert(daemon_id.to_owned(), line),
        None => state.last_said.remove(daemon_id),
    };
}

/// Log that the tunnel to `daemon_id` closed: at debug when [`quiet_close`]
/// says the line adds nothing, else at info.
fn log_close(daemon_id: &str, wait: Duration, said: Option<&String>, before: Option<&String>) {
    let retry_in_secs = wait.as_secs();
    let words = said.map_or("", String::as_str);
    if quiet_close(wait, said, before) {
        tracing::debug!(
            peer = %daemon_id,
            said = words,
            retry_in_secs,
            "the tunnel to a peer closed"
        );
    } else {
        tracing::info!(
            peer = %daemon_id,
            said = words,
            retry_in_secs,
            "the tunnel to a peer closed"
        );
    }
}

/// `Waiting` while the exits of `daemon_id`'s `ssh` set a later start and no
/// wake asks for one now. A changed spec is an edited host: it does not wait
/// for the old one.
pub(super) fn backoff_gate(
    state: &mut State,
    daemon_id: &str,
    spec: &TunnelSpec,
    now: Instant,
    wake: bool,
) -> Option<Ensured> {
    let failing = state.failing.get(daemon_id)?;
    if failing.spec != *spec {
        state.failing.remove(daemon_id);
        state.edited(daemon_id);
    } else if now < failing.next_at && !wake {
        return Some(Ensured::Waiting {
            retry_in: failing.next_at - now,
        });
    }
    None
}

/// Whether the `closed` line of an exit goes to debug, not info: at the
/// longest wait, an `ssh` that says the same as the one before adds nothing.
pub(super) fn quiet_close(wait: Duration, said: Option<&String>, before: Option<&String>) -> bool {
    wait == LONGEST && said == before
}

impl State {
    /// The failing record of `daemon_id`, new when it has none.
    fn failing_of(&mut self, daemon_id: &str, spec: &TunnelSpec, now: Instant) -> &mut Failing {
        self.failing
            .entry(daemon_id.to_owned())
            .or_insert_with(|| Failing {
                spec: spec.clone(),
                exits: 0,
                next_at: now,
                pair: None,
            })
    }

    /// A host found by name tries its two addresses as a pair. The first exit
    /// of a pair is not counted, and the other address starts with no wait;
    /// the second keeps why both failed and counts as the exit of the pair.
    /// Whether `exited` opened a pair.
    fn opens_pair(
        &mut self,
        daemon_id: &str,
        spec: &TunnelSpec,
        now: Instant,
        exit: &Exit,
    ) -> bool {
        if exit.answered || spec_by_name(spec).is_none() {
            return false;
        }
        let failing = self.failing_of(daemon_id, spec, now);
        // The host answered at this address, so the other one is not tried.
        if exit.key_refused.is_some() {
            failing.pair = None;
            return false;
        }
        let Some((first, first_said)) = failing.pair.take() else {
            failing.pair = Some((exit.attempt, exit.said.clone()));
            failing.next_at = now;
            return true;
        };
        let pair = [
            (first, first_said.as_deref()),
            (exit.attempt, exit.said.as_deref()),
        ];
        let lost = verdict(spec, pair);
        self.lost.insert(daemon_id.to_owned(), lost);
        false
    }

    /// Count an exit of `daemon_id`'s `ssh`, whose spec is the one the caller
    /// asks for, and return how long the next one waits.
    fn exited(&mut self, daemon_id: &str, spec: &TunnelSpec, now: Instant) -> Duration {
        let failing = self.failing_of(daemon_id, spec, now);
        let wait = wait_after(failing.exits);
        failing.exits += 1;
        failing.next_at = now + wait;
        wait
    }
}
