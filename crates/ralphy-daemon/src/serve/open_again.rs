//! The daemon asks Windows again for a store key that did not open at its start, so its secrets
//! open with no restart (ADR-0109, amendment of 2026-12-31).

use std::path::Path;
use std::sync::Arc;
use std::time::Duration;

use super::first_sealing::{prepare_store, ToSeal};
use crate::{auth, sealed};

/// The waits before the first questions; then `LAST_WAIT` repeats.
const FIRST_WAITS: [Duration; 5] = [
    Duration::from_secs(30),
    Duration::from_mins(1),
    Duration::from_mins(2),
    Duration::from_mins(4),
    Duration::from_mins(8),
];
const LAST_WAIT: Duration = Duration::from_mins(10);

/// Starts to ask again when the store key waits for Windows, or can still come to wait because
/// an update delays the first sealing. It ends when the wait is over, or with the daemon.
pub(super) fn spawn(
    again: Option<ToSeal>,
    auth: &Arc<auth::AuthState>,
    stop: tokio::sync::watch::Receiver<bool>,
) {
    let can_wait = |again: &ToSeal| sealed::waits_for_windows(&again.store) || again.is_late();
    let Some(again) = again.filter(can_wait) else {
        return;
    };
    tokio::spawn(ask_until_open(again, Arc::clone(auth), stop));
}

async fn ask_until_open(
    again: ToSeal,
    auth: Arc<auth::AuthState>,
    mut stop: tokio::sync::watch::Receiver<bool>,
) {
    for wait in FIRST_WAITS.into_iter().chain(std::iter::repeat(LAST_WAIT)) {
        tokio::select! {
            _ = stop.changed() => return,
            () = tokio::time::sleep(wait) => {}
        }
        let (again, auth) = (again.clone(), Arc::clone(&auth));
        match tokio::task::spawn_blocking(move || ask_once(&again, &auth)).await {
            Ok(true) => return,
            Ok(false) => {}
            Err(e) => tracing::warn!(error = %e, "asking Windows again did not complete"),
        }
    }
}

/// Asks once when the store key waits. Returns whether there is nothing left to do. After the
/// wait every secret is read again, so the list of the ones that do not open is correct, and the
/// login policy is computed from them. A closed policy that cannot be computed for another
/// reason is tried again too: only that lets somebody in after the repair.
fn ask_once(again: &ToSeal, auth: &auth::AuthState) -> bool {
    let store: &Path = &again.store;
    let late = again.is_late();
    if !sealed::waits_for_windows(store) && !auth.is_closed() {
        return !late;
    }
    if !sealed::open_again(store) {
        return false;
    }
    // The late sealing does this work, unless the update went back.
    if !late {
        prepare_store(store, &again.in_settings, &again.peer_stores);
    }
    // It also wakes the task that announces this daemon to its peers.
    match auth.rebuild_in(store) {
        Ok(()) => tracing::info!("the secrets of this store were read again"),
        Err(e) => tracing::warn!(error = %e, "the login policy stays as it is"),
    }
    !late && !auth.is_closed()
}

#[cfg(test)]
mod tests;
