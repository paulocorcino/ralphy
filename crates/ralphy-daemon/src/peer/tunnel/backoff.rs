//! The exits of a peer's `ssh` since the peer last answered, and how long the
//! next `ssh` waits because of them.

use std::time::{Duration, Instant};

use super::{Ensured, Held, State, TunnelSpec};

/// How long to wait before the next `ssh` after the one before exited with no
/// answer from its peer: the first exit is replaced at once (a short VPN drop),
/// then the wait doubles up to 10 minutes, which is 6 `ssh` an hour.
pub(super) const WAITS: [Duration; 7] = [
    Duration::ZERO,
    Duration::from_secs(30),
    Duration::from_secs(60),
    Duration::from_secs(120),
    Duration::from_secs(240),
    Duration::from_secs(480),
    Duration::from_secs(600),
];

/// The exits of a peer's `ssh` since the peer last answered: the spec they
/// ran, how many, and when the next `ssh` may start.
pub(super) struct Failing {
    spec: TunnelSpec,
    exits: usize,
    next_at: Instant,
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
    let said = exited.said.settle();
    // The exit of an edited host's old `ssh` is not counted: the
    // new spec starts now.
    let wait = if exited.spec == *spec {
        state.exited(daemon_id, spec, now)
    } else {
        state.failing.remove(daemon_id);
        Duration::ZERO
    };
    log_close(
        daemon_id,
        wait,
        said.as_ref(),
        state.last_said.get(daemon_id),
    );
    match said {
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
    wait == WAITS[WAITS.len() - 1] && said == before
}

impl State {
    /// Count an exit of `daemon_id`'s `ssh`, whose spec is the one the caller
    /// asks for, and return how long the next one waits.
    fn exited(&mut self, daemon_id: &str, spec: &TunnelSpec, now: Instant) -> Duration {
        let failing = self
            .failing
            .entry(daemon_id.to_owned())
            .or_insert_with(|| Failing {
                spec: spec.clone(),
                exits: 0,
                next_at: now,
            });
        let wait = WAITS[failing.exits.min(WAITS.len() - 1)];
        failing.exits += 1;
        failing.next_at = now + wait;
        wait
    }
}
