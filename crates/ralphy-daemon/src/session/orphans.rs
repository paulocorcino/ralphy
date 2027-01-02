//! The thread that removes the ended orphans of the consoles, in
//! `process-group` mode on Linux (ADR-0088 D2, amendment 2027-01-02).

use std::sync::Once;
use std::time::Duration;

use ralphy_proc_util::container::OrphanReaper;

/// How often the daemon looks for ended orphans.
const LOOK_EVERY: Duration = Duration::from_secs(5);

/// Starts the thread, once for the whole process: the subreaper is the process.
pub(super) fn keep_reaping() {
    static STARTED: Once = Once::new();
    STARTED.call_once(|| {
        let started = std::thread::Builder::new()
            .name("orphan-reaper".to_owned())
            .spawn(reap_for_ever);
        if let Err(e) = started {
            tracing::warn!(error = %e, "the ended orphans of the consoles are not removed");
        }
    });
}

fn reap_for_ever() {
    let mut reaper = OrphanReaper::default();
    loop {
        match reaper.reap() {
            Ok(0) => {}
            Ok(count) => tracing::debug!(count, "removed ended orphans of consoles"),
            Err(e) => tracing::debug!(error = %e, "could not remove the ended orphans"),
        }
        std::thread::sleep(LOOK_EVERY);
    }
}
