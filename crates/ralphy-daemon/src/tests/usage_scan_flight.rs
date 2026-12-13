//! The usage scan is shared by the callers of one `since` and runs off the reactor.

use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::sync::Arc;
use std::time::{Duration, Instant};

use crate::routes::{shared_usage_scan, ScanInputs, UsageFlight};
use crate::usage::UsageContribution;
use crate::StorePaths;

fn inputs() -> ScanInputs {
    ScanInputs {
        usage_dir: std::path::PathBuf::new(),
        stores: StorePaths::default(),
        registry_path: std::path::PathBuf::new(),
        memo: Arc::default(),
    }
}

/// A scan that counts itself and holds the blocking thread for `hold`.
fn counting_scan(
    count: &Arc<AtomicU64>,
    hold: Duration,
) -> impl FnOnce(&ScanInputs, Option<&str>) -> UsageContribution + Send + 'static {
    let count = Arc::clone(count);
    move |_, _| {
        count.fetch_add(1, Ordering::SeqCst);
        std::thread::sleep(hold);
        UsageContribution {
            daemon_id: None,
            records: Vec::new(),
            interactive: Vec::new(),
        }
    }
}

#[tokio::test]
async fn usage_and_spend_scans_at_once_share_one_read() {
    let flight = UsageFlight::new(Duration::ZERO);
    let scan_inputs = inputs();
    let count = Arc::new(AtomicU64::new(0));
    let hold = Duration::from_millis(100);
    let (usage, spend) = tokio::join!(
        shared_usage_scan(&flight, &scan_inputs, None, counting_scan(&count, hold)),
        shared_usage_scan(&flight, &scan_inputs, None, counting_scan(&count, hold)),
    );
    assert!(usage.is_ok() && spend.is_ok());
    assert_eq!(count.load(Ordering::SeqCst), 1);
}

#[tokio::test]
async fn usage_scans_with_different_since_do_not_share() {
    let flight = UsageFlight::new(Duration::ZERO);
    let scan_inputs = inputs();
    let count = Arc::new(AtomicU64::new(0));
    let hold = Duration::from_millis(100);
    let since = Some("2026-01-01T00:00:00+00:00".to_owned());
    let (all, recent) = tokio::join!(
        shared_usage_scan(&flight, &scan_inputs, None, counting_scan(&count, hold)),
        shared_usage_scan(&flight, &scan_inputs, since, counting_scan(&count, hold)),
    );
    assert!(all.is_ok() && recent.is_ok());
    assert_eq!(count.load(Ordering::SeqCst), 2);
}

#[tokio::test]
async fn the_usage_scan_runs_off_the_reactor() {
    let flight = UsageFlight::new(Duration::ZERO);
    let scan_inputs = inputs();
    let ticks = Arc::new(AtomicU64::new(0));
    let saw_ticks = Arc::new(AtomicBool::new(false));
    let ticker = {
        let ticks = Arc::clone(&ticks);
        tokio::spawn(async move {
            loop {
                tokio::time::sleep(Duration::from_millis(1)).await;
                ticks.fetch_add(1, Ordering::SeqCst);
            }
        })
    };
    // The scan waits for the ticker, which only runs while the reactor is free.
    let scan = {
        let ticks = Arc::clone(&ticks);
        let saw_ticks = Arc::clone(&saw_ticks);
        move |_: &ScanInputs, _: Option<&str>| {
            let deadline = Instant::now() + Duration::from_secs(10);
            while ticks.load(Ordering::SeqCst) < 3 && Instant::now() < deadline {
                std::thread::sleep(Duration::from_millis(1));
            }
            saw_ticks.store(ticks.load(Ordering::SeqCst) >= 3, Ordering::SeqCst);
            UsageContribution {
                daemon_id: None,
                records: Vec::new(),
                interactive: Vec::new(),
            }
        }
    };
    let result = shared_usage_scan(&flight, &scan_inputs, None, scan).await;
    ticker.abort();
    assert!(result.is_ok());
    assert!(
        saw_ticks.load(Ordering::SeqCst),
        "the reactor stalled during the scan"
    );
}

/// The text of `fn <name>(` up to the closing brace at column 0.
fn body_of<'a>(source: &'a str, name: &str) -> &'a str {
    let start = source
        .find(&format!("fn {name}("))
        .unwrap_or_else(|| panic!("no fn {name}"));
    let rest = source.get(start..).unwrap_or_default();
    rest.split_once("\n}\n").map_or(rest, |(body, _)| body)
}

#[test]
fn every_usage_route_scans_through_the_shared_scan() {
    let source = include_str!("../routes/api_usage.rs");
    let production = source.split("#[cfg(test)]").next().unwrap_or(source);
    assert_eq!(
        production.matches("local_usage_contribution(").count(),
        1,
        "only the definition of the local scan may be called by name"
    );
    for route in ["usage_route", "usage_local_route", "spend_route"] {
        assert!(
            body_of(production, route).contains("shared_usage_scan(&flight,"),
            "{route} must scan through shared_usage_scan"
        );
    }
}
