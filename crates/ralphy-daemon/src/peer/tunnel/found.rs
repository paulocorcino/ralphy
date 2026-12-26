//! Which address of a host found by name answered last, and why the last
//! attempts to a host failed.

use std::time::Instant;

use super::backoff::Failing;
use super::by_name::{dialled, Attempt};
use super::{State, TunnelSpec};
use crate::peer::askpass::KeyRefused;

/// Why the attempts to a host failed.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Lost {
    /// Neither address answered, or the name did not resolve.
    NoAnswer,
    /// A computer with another host key answered at `address`.
    OtherComputer { address: String },
    /// The host accepts the peer key, and `ssh` could not use it.
    PeerKey(KeyRefused),
}

/// Whether the last line of an `ssh` says it refused the host key.
fn key_refused(line: &str) -> bool {
    line.contains("Host key verification failed")
        || line.contains("REMOTE HOST IDENTIFICATION HAS CHANGED")
}

/// Why a pair failed, from the attempt and the last line of each `ssh`.
pub(super) fn verdict(spec: &TunnelSpec, pair: [(Attempt, Option<&str>); 2]) -> Lost {
    pair.iter()
        .find(|(_, said)| said.is_some_and(key_refused))
        .map_or(Lost::NoAnswer, |(attempt, _)| Lost::OtherComputer {
            address: dialled(spec, *attempt),
        })
}

impl State {
    /// The address the next `ssh` to `daemon_id` dials: the other one of a
    /// pair whose first attempt failed, else the one that answered last.
    /// A host with no attempt by name never opens a pair, so it stays saved.
    pub(super) fn next_attempt(&self, daemon_id: &str) -> Attempt {
        match self.failing.get(daemon_id).and_then(Failing::half_tried) {
            Some(failed) => failed.other(),
            None => self.in_use.get(daemon_id).copied().unwrap_or_default(),
        }
    }

    /// The peer answered a dial made at `dialled_at`: the held `ssh` carried
    /// it, unless it started after the dial, so its address is the one in use,
    /// and the log says so when it changes. Whether it is the first answer
    /// through this `ssh`.
    pub(super) fn answered(&mut self, daemon_id: &str, dialled_at: Instant) -> bool {
        self.failing.remove(daemon_id);
        self.lost.remove(daemon_id);
        let Some(held) = self
            .held
            .get_mut(daemon_id)
            .filter(|held| held.started <= dialled_at)
        else {
            return false;
        };
        let came_up = !std::mem::replace(&mut held.answered, true);
        let attempt = held.attempt;
        let before = self.in_use.insert(daemon_id.to_owned(), attempt);
        if before.unwrap_or_default() != attempt {
            let address = dialled(&held.spec, attempt);
            tracing::info!(peer = %daemon_id, %address, "a peer answers at another address");
        }
        came_up
    }

    /// Keep why the last `ssh` could not use the peer key; `None` clears it.
    pub(super) fn key_refused(&mut self, daemon_id: &str, why: Option<KeyRefused>) {
        match why {
            Some(why) => {
                self.lost.insert(daemon_id.to_owned(), Lost::PeerKey(why));
            }
            None if matches!(self.lost.get(daemon_id), Some(Lost::PeerKey(_))) => {
                self.lost.remove(daemon_id);
            }
            None => {}
        }
    }

    /// The host was edited: what was learned about its old address is gone.
    pub(super) fn edited(&mut self, daemon_id: &str) {
        self.in_use.remove(daemon_id);
        self.lost.remove(daemon_id);
    }
}
