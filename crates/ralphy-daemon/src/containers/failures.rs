//! How long a search is kept when an engine failed in a way that can pass
//! (ADR-0105 D5).

use std::sync::{Arc, Mutex, MutexGuard, PoisonError};
use std::time::Duration;

use ralphy_containers::FoundEngine;

use super::SEARCH_KEPT;

/// The time after a first failure. It doubles while the engine fails again in
/// the same way, up to [`SEARCH_KEPT`].
const FIRST: Duration = Duration::from_secs(5);

/// An engine that failed in a way that can pass.
#[derive(Debug, Clone)]
pub(super) struct Failing {
    pub(super) engine: FoundEngine,
    /// How long its search is kept.
    pub(super) kept: Duration,
}

/// The failures of the last search that ended, for the next one.
#[derive(Debug, Clone, Default)]
pub(super) struct Failures(Arc<Mutex<Vec<Failing>>>);

impl Failures {
    /// Takes the result of a search in place of the last one, and gives its
    /// failures. An engine that is none of them starts again with the first time.
    pub(super) fn take<'a>(
        &self,
        found: impl IntoIterator<Item = &'a FoundEngine>,
    ) -> Vec<Failing> {
        let mut last = self.lock();
        let failing = found.into_iter().filter(|one| one.failure_can_pass());
        let failing = failing.map(|engine| {
            let before = last
                .iter()
                .find(|before| engine.fails_again(&before.engine));
            Failing {
                engine: engine.clone(),
                kept: before.map_or(FIRST, |before| (before.kept * 2).min(SEARCH_KEPT)),
            }
        });
        let failing: Vec<_> = failing.collect();
        last.clone_from(&failing);
        failing
    }

    /// The next failure of each engine is its first one.
    pub(super) fn forget(&self) {
        self.lock().clear();
    }

    fn lock(&self) -> MutexGuard<'_, Vec<Failing>> {
        self.0.lock().unwrap_or_else(PoisonError::into_inner)
    }
}
