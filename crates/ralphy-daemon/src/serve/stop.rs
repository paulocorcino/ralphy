//! The stop of the daemon: what asks for it, and who hears it.

use std::path::Path;
use std::sync::{Arc, OnceLock, Weak};
use std::time::Duration;

use crate::session::SessionManager;

/// How long the stop waits for what runs in containers: the cleanup of a shell takes 3.4 s
/// (spike D8), and `ralphy daemon stop` waits 10 s in all.
pub(crate) const CONTAINERS_WAIT: Duration = Duration::from_secs(5);

/// One task waits for the signal and fans it out on the watch: every `/ws`
/// loop and every listener's graceful shutdown wait on a receiver, so a
/// held-open heartbeat cannot stall the stop.
pub(super) fn spawn_shutdown_fanout(shutdown_tx: tokio::sync::watch::Sender<bool>) {
    tokio::spawn(async move {
        shutdown_signal().await;
        announce_stop(sessions_of_the_stop().as_deref(), &shutdown_tx);
    });
}

/// Tell `sessions` first: a console that ends after the request is not ended
/// by the operator.
pub(crate) fn announce_stop(
    sessions: Option<&SessionManager>,
    shutdown_tx: &tokio::sync::watch::Sender<bool>,
) {
    if let Some(sessions) = sessions {
        sessions.begin_stop();
    }
    if let Err(e) = shutdown_tx.send(true) {
        tracing::debug!(error = %e, "nothing was waiting for the shutdown");
    }
}

/// Windows ends the session and this process: save now, because it gives about
/// 5 seconds and ends the agents next (ADR-0083 amendment 2026-12-28 (3)). The
/// containers are not waited for. The clean stop that follows is for the case
/// that Windows lets the process run.
#[cfg(windows)]
pub(super) fn end_with_the_session(store: &Path) {
    tracing::info!("shutdown requested (Windows ends the session)");
    save_for_the_next_start(sessions_of_the_stop().as_deref(), store);
    request_stop();
}

/// Keep every console of `sessions` active with its screen, and leave the mark
/// that a shutdown ended the daemon of `store`.
#[cfg(any(windows, test))]
pub(crate) fn save_for_the_next_start(sessions: Option<&SessionManager>, store: &Path) {
    if let Some(sessions) = sessions {
        sessions.begin_stop();
    }
    // Before the screens: the tray needs the mark, and a save can be cut.
    if let Err(e) = crate::shutdown_mark::set_in(store) {
        tracing::warn!("the mark of the shutdown was not written: {e:#}");
    }
    if let Some(sessions) = sessions {
        sessions.save_screens();
        tracing::info!("saved the screen of every console");
    }
}

/// Save the screens at a clean stop of the daemon of `store`. A shutdown of
/// Windows saved them already, and would cut a second save in the middle of a file.
pub(crate) fn save_after_the_drain(sessions: &SessionManager, store: Option<&Path>) {
    if store.is_some_and(crate::shutdown_mark::is_set_in) {
        return;
    }
    sessions.save_screens();
    tracing::info!("saved the screen of every console");
}

/// Resolves when the operator asks the foreground daemon to stop. Ctrl+C maps
/// to a console event on Windows and SIGINT on Unix — `tokio::signal::ctrl_c`
/// covers both, keeping shutdown cross-platform without cfg splits.
pub(crate) async fn shutdown_signal() {
    tokio::select! {
        () = ctrl_c() => tracing::info!("shutdown requested (Ctrl+C)"),
        () = terminate() => tracing::info!("shutdown requested (SIGTERM)"),
        () = STOP.notified() => tracing::info!("shutdown requested (a clean stop)"),
    }
}

/// SIGTERM, which systemd, launchd and `kill` send. Windows has none.
#[cfg(unix)]
async fn terminate() {
    use tokio::signal::unix::{signal, SignalKind};
    match signal(SignalKind::terminate()) {
        Ok(mut term) => {
            term.recv().await;
        }
        Err(e) => {
            tracing::error!(error = %e, "failed to listen for SIGTERM");
            std::future::pending::<()>().await;
        }
    }
}

#[cfg(not(unix))]
async fn terminate() {
    std::future::pending::<()>().await;
}

/// The session manager whose screens a clean stop saves after the drain and
/// before the trees end with this process (ADR-0083 D6).
static SAVED_AT_STOP: OnceLock<Weak<SessionManager>> = OnceLock::new();

/// The manager that [`save_at_stop`] registered, while it lives.
pub(super) fn sessions_of_the_stop() -> Option<Arc<SessionManager>> {
    SAVED_AT_STOP.get().and_then(Weak::upgrade)
}

/// Register `sessions` as the manager a clean stop saves. The first one wins:
/// production builds one router.
pub(crate) fn save_at_stop(sessions: &Arc<SessionManager>) {
    if SAVED_AT_STOP.set(Arc::downgrade(sessions)).is_err() {
        tracing::debug!("a session manager is already saved at stop");
    }
}

async fn ctrl_c() {
    if let Err(e) = tokio::signal::ctrl_c().await {
        tracing::error!(error = %e, "failed to listen for Ctrl+C; running until killed");
        std::future::pending::<()>().await;
    }
}

/// A request from inside the process to stop serving. Process-wide, like
/// Ctrl+C: there is one listener per process, and `router` stays free of a
/// handle that only production uses.
static STOP: tokio::sync::Notify = tokio::sync::Notify::const_new();

/// Ask the daemon to shut down cleanly, the same way Ctrl+C does. `notify_one`
/// keeps the permit when nothing is waiting yet, so the request is never lost.
pub(crate) fn request_stop() {
    STOP.notify_one();
}
