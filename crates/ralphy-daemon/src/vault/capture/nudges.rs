//! The task that reads the nudges of one followed checkout and captures a folder once it is
//! quiet.

use std::collections::BTreeMap;
use std::path::{Path, PathBuf};
use std::sync::{Arc, Weak};

use tokio::sync::broadcast::error::RecvError;
use tokio::time::Instant;

use super::Capture;
use crate::watch::DirtyRx;

/// What a nudge captures: the vault `key`, its `repo`, and the folder of the nudge, or `None`
/// for every folder.
pub(in crate::vault) type Scan = fn(&Arc<Capture>, &Path, Option<&str>, Option<&str>);

/// Reads the nudges of one vault and runs `scan` on a folder once it was quiet for the quiet
/// time. A lost nudge scans every folder.
pub(in crate::vault) async fn nudged(
    capture: Weak<Capture>,
    key: PathBuf,
    repo: Option<String>,
    mut rx: DirtyRx,
    scan: Scan,
) {
    let mut due: BTreeMap<Option<String>, Instant> = BTreeMap::new();
    loop {
        let wake = due.values().min().copied();
        tokio::select! {
            nudge = rx.recv() => {
                let Some(quiet) = capture.upgrade().map(|c| c.quiet) else { return };
                let dir = match nudge {
                    Ok((_, rel)) => Some(rel),
                    Err(RecvError::Lagged(_)) => None,
                    Err(RecvError::Closed) => return,
                };
                due.insert(dir, Instant::now() + quiet);
            }
            () = sleep_until(wake) => {
                for dir in take_due(&mut due) {
                    let Some(capture) = capture.upgrade() else { return };
                    let (key, repo) = (key.clone(), repo.clone());
                    let run = move || scan(&capture, &key, repo.as_deref(), dir.as_deref());
                    if let Err(e) = tokio::task::spawn_blocking(run).await {
                        tracing::warn!(error = %e, "a vault capture stopped");
                    }
                }
            }
        }
    }
}

async fn sleep_until(wake: Option<Instant>) {
    match wake {
        Some(at) => tokio::time::sleep_until(at).await,
        None => std::future::pending().await,
    }
}

/// The folders whose quiet time is over, taken out of `due`.
fn take_due(due: &mut BTreeMap<Option<String>, Instant>) -> Vec<Option<String>> {
    let now = Instant::now();
    let ready: Vec<Option<String>> = due
        .iter()
        .filter(|(_, at)| **at <= now)
        .map(|(dir, _)| dir.clone())
        .collect();
    for dir in &ready {
        due.remove(dir);
    }
    ready
}
