//! Work the tree routes keep off the reactor.

use std::sync::Arc;
use std::time::Duration;

use crate::{fleet, routes, watch};

const CONN_SOURCE: &str = include_str!("../routes/ws_tree/conn.rs");

/// The text of one `fn` of `source`, from its signature to the first `close`.
fn body_of<'a>(source: &'a str, signature: &str, close: &str) -> &'a str {
    let from = source
        .find(signature)
        .unwrap_or_else(|| panic!("conn.rs must keep `{signature}`"));
    let rest = source.get(from..).unwrap_or_default();
    rest.split_once(close)
        .unwrap_or_else(|| panic!("`{signature}` must close"))
        .0
}

/// A watch setup reads the registry, resolves the checkout and registers an OS
/// watch: all blocking. Run on the reactor it stalled every socket the worker
/// served.
// pin: the tree watch setup runs in `blocking_read` —
// no test can park a reactor worker on a cold directory, so only the source shows it.
#[test]
fn the_tree_watch_setup_runs_in_blocking_read() {
    let body = body_of(CONN_SOURCE, "async fn watch_local(", "\n    }\n");
    let (before, after) = body
        .split_once("blocking_read(")
        .expect("watch_local must run its setup through blocking_read");
    let (closure, after) = after
        .split_once(".await")
        .expect("watch_local must await the blocking setup");
    let outside = format!("{before}{after}");
    assert!(
        closure.contains("open_local_watches("),
        "the setup closure must call open_local_watches"
    );
    for call in ["open_local_watches(", "registry_root(", ".watch("] {
        assert!(
            !outside.contains(call),
            "watch_local must not call {call} outside its blocking_read closure"
        );
    }
    // Without whitespace, so the formatter's line breaks do not hide a call.
    let setup: String = (body_of(CONN_SOURCE, "fn open_local_watches(", "\n}\n"))
        .split_whitespace()
        .collect();
    assert!(
        setup.contains("registry_root(") && setup.contains("watchers.watch("),
        "open_local_watches must hold the registry read and the watch"
    );
    let whole: String = CONN_SOURCE.split_whitespace().collect();
    assert_eq!(
        whole.matches("watchers.watch(").count(),
        1,
        "the manager's watch is called from one place only"
    );
}

/// The poll route no longer sweeps, so the timer alone ends a subscription
/// nobody polls.
#[tokio::test(start_paused = true)]
async fn an_idle_peer_watch_subscription_still_expires_on_the_timer() {
    let dir = tempfile::tempdir().expect("tempdir");
    let watchers = Arc::new(watch::WatcherManager::new(watch::MAX_WATCHES));
    let subs = Arc::new(fleet::watchsub::WatchSubs::new(Arc::clone(&watchers)));
    subs.subscribe("idle", "owner/repo", dir.path(), &[String::new()])
        .expect("subscribe");
    assert_eq!(watchers.watch_refcount("owner/repo", ""), 1);

    routes::spawn_watch_sub_sweep(&subs);
    tokio::time::sleep(fleet::watchsub::IDLE_EXPIRY + Duration::from_secs(60)).await;

    assert_eq!(
        watchers.watch_refcount("owner/repo", ""),
        0,
        "the sweep timer must release a subscription idle past the expiry"
    );
}
