//! The two rhythms that keep the registry's rows (ADR-0088 D6): the job
//! events, read by one thread, and a resync of every console each minute.
//! Both hold the registry by a `Weak` and end with it.

use std::sync::Weak;
use std::time::Duration;

use super::Registry;

/// How often every console's member list is read again.
const RESYNC_EVERY: Duration = Duration::from_secs(60);

/// Starts the task that resyncs every console each [`RESYNC_EVERY`]. Needs a
/// tokio runtime; without one, the rows follow the events alone.
pub(crate) fn start_resync(registry: Weak<Registry>) {
    let Ok(runtime) = tokio::runtime::Handle::try_current() else {
        tracing::warn!("no runtime: the console member lists are not read again");
        return;
    };
    runtime.spawn(async move {
        let mut tick = tokio::time::interval(RESYNC_EVERY);
        tick.set_missed_tick_behavior(tokio::time::MissedTickBehavior::Skip);
        tick.tick().await;
        loop {
            tick.tick().await;
            let Some(registry) = registry.upgrade() else {
                break;
            };
            if let Err(e) = tokio::task::spawn_blocking(move || registry.resync_all()).await {
                tracing::warn!(error = %e, "the console resync stopped");
            }
        }
    });
}

/// How long the job thread waits for an event before it checks the registry is alive.
#[cfg(windows)]
const EVENT_WAIT: Duration = Duration::from_secs(1);

/// Starts the thread that reads the job events of `port` into the registry.
#[cfg(windows)]
pub(crate) fn start_job_reader(
    port: std::sync::Arc<ralphy_proc_util::container::JobPort>,
    registry: Weak<Registry>,
) {
    let reader = move || loop {
        let event = port.next(EVENT_WAIT);
        let Some(registry) = registry.upgrade() else {
            break;
        };
        if let Some((key, event)) = event {
            registry.on_event(key, event);
        }
    };
    let started = std::thread::Builder::new()
        .name("console-job-events".to_owned())
        .spawn(reader);
    if let Err(e) = started {
        tracing::warn!(error = %e, "the console job events are not read");
    }
}
