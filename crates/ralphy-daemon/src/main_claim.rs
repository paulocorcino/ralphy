//! The claim of a main daemon on this daemon: which main daemon claimed it
//! last, and when. The Telegram claim (`POST /api/telegram/main`) uses it.

use std::sync::{Arc, Mutex};
use std::time::{Duration, SystemTime};

/// How long the claim of a main daemon holds. The main claims every minute,
/// so a peer whose main stopped sends by itself again after three minutes.
pub(crate) const CLAIM_HOLDS: Duration = Duration::from_mins(3);

/// The last claim of a main daemon on this daemon, in memory only: after a
/// restart the main's next claim comes within a minute.
#[derive(Debug, Default)]
pub(crate) struct Claim {
    last: Option<(String, SystemTime)>,
}

/// The claim, shared by the route that takes it and the code that reads it.
pub(crate) type SharedClaim = Arc<Mutex<Claim>>;

impl Claim {
    /// The main daemon `main` claimed this daemon at `at`.
    pub(crate) fn take(&mut self, main: String, at: SystemTime) {
        self.last = Some((main, at));
    }

    /// The main daemon whose claim holds at `now`. A claim the clock puts
    /// after `now` is a fresh one.
    pub(crate) fn holder(&self, now: SystemTime) -> Option<&str> {
        let (main, at) = self.last.as_ref()?;
        let age = now.duration_since(*at).unwrap_or(Duration::ZERO);
        (age < CLAIM_HOLDS).then_some(main.as_str())
    }
}

/// The main daemon whose claim on this daemon holds at `now`. A poisoned
/// lock is logged and holds no claim.
pub(crate) fn holder_at(claim: &SharedClaim, now: SystemTime) -> Option<String> {
    match claim.lock() {
        Ok(claim) => claim.holder(now).map(str::to_owned),
        Err(e) => {
            tracing::warn!(error = %e, "the claim of a main daemon is poisoned");
            None
        }
    }
}
