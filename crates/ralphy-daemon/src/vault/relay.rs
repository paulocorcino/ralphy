//! The relay grants a daemon makes for the checkouts it holds (ADR-0092 D10a): one is made when
//! a relayed verb gives the right password. They live in memory only, so a restart ends them.

use std::path::{Path, PathBuf};
use std::sync::{LazyLock, Mutex, PoisonError};
use std::time::{Duration, Instant};

use crate::auth::ct_eq;

/// How long a grant lasts after it is made.
pub(crate) const GRANT_LIFE: Duration = Duration::from_hours(8);

/// The request header that carries a grant from the daemon that relays to the peer.
pub(crate) const GRANT_HEADER: &str = "x-ralphy-vault-grant";

/// The reply field that carries a new grant from the peer to the daemon that relays.
pub(crate) const GRANT_FIELD: &str = "relay_grant";

/// The grants this daemon made, for the checkouts it holds.
pub(crate) static GRANTS: LazyLock<Grants> = LazyLock::new(Grants::default);

struct Grant {
    token: String,
    checkout: PathBuf,
    made: Instant,
}

/// The grants a daemon made, each for one checkout of its own.
#[derive(Default)]
pub(crate) struct Grants {
    made: Mutex<Vec<Grant>>,
}

impl Grants {
    /// A new grant for the checkout at `checkout`.
    pub(crate) fn make(&self, checkout: &Path, now: Instant) -> String {
        let mut bytes = [0_u8; 32];
        getrandom::fill(&mut bytes).expect("the OS CSPRNG must be available to mint a token");
        let token = data_encoding::HEXLOWER.encode(&bytes);
        let mut made = self.made.lock().unwrap_or_else(PoisonError::into_inner);
        made.retain(|g| now.duration_since(g.made) < GRANT_LIFE);
        made.push(Grant {
            token: token.clone(),
            checkout: checkout.to_path_buf(),
            made: now,
        });
        token
    }

    /// Whether `token` is a live grant this daemon made for the checkout at `checkout`.
    pub(crate) fn holds(&self, token: &[u8], checkout: &Path, now: Instant) -> bool {
        let made = self.made.lock().unwrap_or_else(PoisonError::into_inner);
        made.iter().any(|g| {
            ct_eq(g.token.as_bytes(), token)
                && g.checkout == checkout
                && now.duration_since(g.made) < GRANT_LIFE
        })
    }

    /// Ends every grant of the checkout at `checkout`: its password changed, or a conflict
    /// pick put another vault in its place.
    pub(crate) fn end_checkout(&self, checkout: &Path) {
        self.made
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .retain(|g| g.checkout != checkout);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_grant_holds_until_it_ends() {
        let grants = Grants::default();
        let a = Path::new("/work/a");
        let start = Instant::now();
        let token = grants.make(a, start);
        assert!(grants.holds(token.as_bytes(), a, start));
        assert!(
            !grants.holds(b"forged", a, start),
            "a token this daemon never made"
        );
        let last = start + Duration::from_secs(8 * 3600 - 1);
        assert!(grants.holds(token.as_bytes(), a, last));
        assert!(
            !grants.holds(token.as_bytes(), a, start + GRANT_LIFE),
            "8 hours end it"
        );
        grants.end_checkout(a);
        assert!(
            !grants.holds(token.as_bytes(), a, start),
            "a new password ends it"
        );
    }
}
