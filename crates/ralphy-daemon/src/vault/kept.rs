//! The relay grants a daemon keeps for the checkouts of its peers (ADR-0092 D10a). They live
//! in memory only, and the browser never sees them.

use std::sync::{LazyLock, Mutex, PoisonError};
use std::time::Instant;

use super::relay::GRANT_LIFE;

/// The grants this daemon keeps for the checkouts of its peers.
pub(crate) static KEPT: LazyLock<Kept> = LazyLock::new(Kept::default);

/// The checkout of a peer that a kept grant is for.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct PeerCheckout {
    /// The `daemon_id` of the peer.
    pub(crate) peer: String,
    /// The repo, as the peer names it.
    pub(crate) slug: String,
    /// The agent worktree, or "" for the primary checkout.
    pub(crate) checkout: String,
}

struct KeptGrant {
    at: PeerCheckout,
    token: String,
    kept: Instant,
}

/// The grants a daemon keeps, one for each checkout of a peer.
#[derive(Default)]
pub(crate) struct Kept {
    kept: Mutex<Vec<KeptGrant>>,
}

impl Kept {
    /// Keeps `token` for `at`, in place of the grant it had.
    pub(crate) fn keep(&self, at: PeerCheckout, token: String, now: Instant) {
        let mut kept = self.kept.lock().unwrap_or_else(PoisonError::into_inner);
        kept.retain(|k| k.at != at && now.duration_since(k.kept) < GRANT_LIFE);
        kept.push(KeptGrant {
            at,
            token,
            kept: now,
        });
    }

    /// The live grant kept for `at`.
    pub(crate) fn token(&self, at: &PeerCheckout, now: Instant) -> Option<String> {
        let kept = self.kept.lock().unwrap_or_else(PoisonError::into_inner);
        kept.iter()
            .find(|k| k.at == *at && now.duration_since(k.kept) < GRANT_LIFE)
            .map(|k| k.token.clone())
    }

    /// Lets go of the grant kept for `at`: the peer no longer holds it.
    pub(crate) fn forget(&self, at: &PeerCheckout) {
        self.kept
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .retain(|k| k.at != *at);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_kept_grant_is_the_last_one_until_it_ends() {
        let kept = Kept::default();
        let at = PeerCheckout {
            peer: "peer".into(),
            slug: "o/r".into(),
            checkout: String::new(),
        };
        let other = PeerCheckout {
            checkout: "agent-1".into(),
            ..at.clone()
        };
        let start = Instant::now();
        kept.keep(at.clone(), "one".into(), start);
        kept.keep(at.clone(), "two".into(), start);
        assert_eq!(kept.token(&at, start), Some("two".to_owned()));
        assert_eq!(kept.token(&other, start), None);
        assert_eq!(kept.token(&at, start + GRANT_LIFE), None);
        kept.forget(&at);
        assert_eq!(kept.token(&at, start), None);
    }
}
