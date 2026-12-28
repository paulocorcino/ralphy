//! One removal at a time on an engine (ADR-0105 D16): Podman can take another volume for
//! one that a removal at the same time took.

use std::collections::HashMap;
use std::sync::{Arc, Mutex, PoisonError};

use tokio::sync::{Mutex as Turn, OwnedMutexGuard};
use tokio::time::{timeout_at, Instant};

use super::{Ending, EngineKey, Why};

/// The turn of each engine that had a removal, by its ID.
#[derive(Debug, Default)]
pub(super) struct Turns(Mutex<HashMap<String, Arc<Turn<()>>>>);

impl Turns {
    pub(super) fn of(&self, engine: &EngineKey) -> Arc<Turn<()>> {
        let mut turns = self.0.lock().unwrap_or_else(PoisonError::into_inner);
        let turn = turns.entry(engine.as_str().to_owned());
        Arc::clone(turn.or_default())
    }
}

/// Waits for `turn`, but not longer than `until`, and not when the daemon stops.
pub(super) async fn take(
    turn: Arc<Turn<()>>,
    until: Instant,
    mut ending: Ending,
) -> Result<OwnedMutexGuard<()>, Why> {
    tokio::select! {
        biased;
        () = ending.begun() => Err(Why::Ending),
        turn = timeout_at(until, turn.lock_owned()) => turn.map_err(|_elapsed| Why::RemovalRuns),
    }
}
