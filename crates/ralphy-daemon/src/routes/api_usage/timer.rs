//! The hourly usage scan: it keeps the usage snapshots with no open ADE
//! (ADR-0104 D4).

use std::time::Duration;

use super::{shared_usage_scan, ScanInputs, UsageFlight};
use crate::usage::UsageContribution;

/// How often the daemon runs the usage scan on its own.
pub(crate) const EVERY: Duration = Duration::from_hours(1);

/// How long after the start the first scan comes: short, so a daemon that
/// restarts often still keeps, and not at once, so it does not race the page.
pub(crate) const FIRST: Duration = Duration::from_mins(5);

/// Run `scan` once with no `since`, through the shared flight and memo. A
/// failed scan is logged; the next tick runs again.
pub(crate) async fn tick_once<S>(flight: &UsageFlight, inputs: &ScanInputs, scan: S)
where
    S: FnOnce(&ScanInputs, Option<&str>) -> UsageContribution + Send + 'static,
{
    if let Err(error) = shared_usage_scan(flight, inputs, None, scan).await {
        tracing::warn!(%error, "the hourly usage scan failed");
    }
}

/// Tick after `first`, then every `every`, until the daemon stops.
pub(crate) async fn run(
    flight: std::sync::Arc<UsageFlight>,
    inputs: ScanInputs,
    mut shutdown: tokio::sync::watch::Receiver<bool>,
    first: Duration,
    every: Duration,
) {
    let mut ticks = tokio::time::interval_at(tokio::time::Instant::now() + first, every);
    ticks.set_missed_tick_behavior(tokio::time::MissedTickBehavior::Skip);
    loop {
        tokio::select! {
            _ = shutdown.changed() => break,
            _ = ticks.tick() => {
                tick_once(&flight, &inputs, super::local_usage_contribution).await;
            }
        }
    }
}

#[cfg(test)]
mod tests;
