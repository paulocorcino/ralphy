use std::path::Path;
use std::sync::Arc;
use std::time::Duration;

use super::*;
use crate::routes::local_usage_contribution;
use crate::StorePaths;

const TRANSCRIPT: &str = "{\"requestId\":\"r1\",\"timestamp\":\"2026-07-10T10:00:00Z\",\
\"message\":{\"id\":\"m1\",\"model\":\"claude-opus-4-8\",\"usage\":{\"input_tokens\":10,\
\"output_tokens\":1,\"cache_read_input_tokens\":0,\"cache_creation_input_tokens\":0}}}";

fn inputs(usage_dir: &Path, claude_dir: &Path) -> ScanInputs {
    ScanInputs {
        usage_dir: usage_dir.to_path_buf(),
        stores: StorePaths {
            claude_projects_dir: claude_dir.to_path_buf(),
            ..Default::default()
        },
        registry_path: usage_dir.join("repos.toml"),
        memo: Arc::default(),
    }
}

/// The text of every kept snapshot file, in name order.
fn kept_text(usage_dir: &Path) -> String {
    let dir = usage_dir.join("interactive");
    let Ok(entries) = std::fs::read_dir(dir) else {
        return String::new();
    };
    let mut paths: Vec<_> = entries.flatten().map(|e| e.path()).collect();
    paths.sort();
    paths
        .iter()
        .map(|p| std::fs::read_to_string(p).unwrap())
        .collect()
}

fn claude_store() -> tempfile::TempDir {
    let claude_dir = tempfile::tempdir().unwrap();
    let ws = claude_dir.path().join("ws-key");
    std::fs::create_dir_all(&ws).unwrap();
    std::fs::write(ws.join("int-sess.jsonl"), TRANSCRIPT).unwrap();
    claude_dir
}

#[tokio::test]
async fn a_tick_keeps_the_snapshots_and_a_tick_with_no_change_keeps_none() {
    let usage_dir = tempfile::tempdir().unwrap();
    let claude_dir = claude_store();
    let inputs = inputs(usage_dir.path(), claude_dir.path());
    let flight = UsageFlight::new(Duration::ZERO);

    tick_once(&flight, &inputs, local_usage_contribution).await;
    let first = kept_text(usage_dir.path());
    assert_eq!(first.lines().count(), 1, "{first}");
    assert!(first.contains("int-sess"), "{first}");

    tick_once(&flight, &inputs, local_usage_contribution).await;
    assert_eq!(kept_text(usage_dir.path()), first);
}

#[tokio::test]
async fn a_failed_tick_does_not_stop_the_next_one() {
    let usage_dir = tempfile::tempdir().unwrap();
    let claude_dir = claude_store();
    let inputs = inputs(usage_dir.path(), claude_dir.path());
    let flight = UsageFlight::new(Duration::ZERO);

    tick_once(&flight, &inputs, |_, _| panic!("a scan that fails")).await;

    tick_once(&flight, &inputs, local_usage_contribution).await;
    assert_eq!(kept_text(usage_dir.path()).lines().count(), 1);
}

/// Wait in paused time, a second at a time, until a snapshot is kept.
async fn until_kept(usage_dir: &Path) {
    for _ in 0..600 {
        if !kept_text(usage_dir).is_empty() {
            return;
        }
        tokio::time::sleep(Duration::from_secs(1)).await;
    }
    panic!("no snapshot was kept");
}

#[tokio::test(start_paused = true)]
async fn the_timer_keeps_after_its_first_delay_and_ends_on_shutdown() {
    let usage_dir = tempfile::tempdir().unwrap();
    let claude_dir = claude_store();
    let inputs = inputs(usage_dir.path(), claude_dir.path());
    let flight = Arc::new(UsageFlight::new(Duration::ZERO));
    let (stop, shutdown) = tokio::sync::watch::channel(false);
    let first = Duration::from_secs(60);
    let just_before = Duration::from_secs(59);
    let task = tokio::spawn(run(
        flight,
        inputs,
        shutdown,
        first,
        Duration::from_hours(1),
    ));

    tokio::time::sleep(just_before).await;
    assert_eq!(kept_text(usage_dir.path()), "");
    until_kept(usage_dir.path()).await;

    stop.send(true).unwrap();
    tokio::time::timeout(Duration::from_secs(5), task)
        .await
        .expect("the timer ends on shutdown")
        .unwrap();
}

#[tokio::test(start_paused = true)]
async fn the_router_starts_the_timer() {
    let usage_dir = tempfile::tempdir().unwrap();
    let claude_dir = claude_store();
    let (_stop, shutdown) = tokio::sync::watch::channel(false);
    let _router = crate::router(
        None,
        usage_dir.path().join("repos.toml"),
        usage_dir.path().to_path_buf(),
        StorePaths {
            claude_projects_dir: claude_dir.path().to_path_buf(),
            ..Default::default()
        },
        std::time::Instant::now(),
        shutdown,
        crate::auth::AuthState::localhost(),
    );
    tokio::time::sleep(FIRST).await;
    until_kept(usage_dir.path()).await;
}
