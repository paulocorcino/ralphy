//! When a page reads a peer again that is connected but gave no list (ADR-0105 D13).

use std::collections::BTreeMap;
use std::time::Duration;

use tokio::sync::watch;
use tokio::time::Instant;

use crate::containers::Containers;

/// The first waits between two reads while they go on failing.
const WAITS: [Duration; 4] = [
    Duration::from_secs(5),
    Duration::from_secs(10),
    Duration::from_secs(20),
    Duration::from_secs(40),
];
/// Every wait after them.
const LAST_WAIT: Duration = Duration::from_secs(60);

/// The peers whose last read failed, for every page.
#[derive(Debug, Default)]
pub(in crate::containers) struct PeerReads(watch::Sender<Failed>);

#[derive(Debug, Default)]
pub(super) struct Failed {
    /// How many reads were done.
    reads: u64,
    /// The number of the failed read, by the ID of the peer.
    of: BTreeMap<String, u64>,
}

impl Failed {
    pub(super) fn of(&self, daemon: &str) -> Option<u64> {
        self.of.get(daemon).copied()
    }
}

impl PeerReads {
    pub(super) fn follow(&self) -> watch::Receiver<Failed> {
        self.0.subscribe()
    }
}

impl Containers {
    /// Every peer was read; `reads` says of each one whether it gave its list.
    pub(crate) fn peers_were_read(&self, reads: impl Iterator<Item = (String, bool)>) {
        self.peer_reads.0.send_modify(|failed| {
            failed.reads += 1;
            let read = failed.reads;
            let without = reads.filter(|(_, gave_list)| !gave_list);
            failed.of = without.map(|(daemon, _)| (daemon, read)).collect();
        });
    }
}

/// The next read of one peer that one page is told to make.
#[derive(Debug, Default)]
pub(super) struct Again {
    /// The last failed read that was counted.
    counted: Option<u64>,
    /// How many reads the page was told to make.
    told: usize,
    due: Option<Instant>,
}

impl Again {
    pub(super) fn due(&self) -> Option<Instant> {
        self.due
    }

    /// Whether the page is told now. `failed` is the number of the last read, or `None`
    /// when it did not fail or the peer is not connected.
    pub(super) fn is_due(&mut self, failed: Option<u64>, now: Instant) -> bool {
        if failed.is_none() {
            *self = Self::default();
            return false;
        }
        if self.due.is_none() && self.counted != failed {
            let wait = WAITS.get(self.told).copied().unwrap_or(LAST_WAIT);
            self.due = Some(now + wait);
        }
        self.counted = failed;
        let is_due = self.due.take_if(|due| *due <= now).is_some();
        self.told += usize::from(is_due);
        is_due
    }
}

/// Waits until `due`; for ever with none.
pub(super) async fn due_at(due: Option<Instant>) {
    match due {
        Some(due) => tokio::time::sleep_until(due).await,
        None => std::future::pending().await,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_time_between_two_reads_grows_to_a_minute_until_one_works() {
        let mut again = Again::default();
        let mut now = Instant::now();
        let mut read = 0;
        for seconds in [5, 10, 20, 40, 60, 60] {
            read += 1;
            assert!(!again.is_due(Some(read), now));
            // Another page reads it meanwhile.
            read += 1;
            let almost = now + Duration::from_millis(seconds * 1000 - 1);
            assert!(!again.is_due(Some(read), almost), "before {seconds} s");
            now += Duration::from_secs(seconds);
            assert!(again.is_due(Some(read), now), "after {seconds} s");
            assert!(!again.is_due(Some(read), now), "once");
            assert_eq!(again.due(), None, "it waits for the read of the page");
        }
        assert!(!again.is_due(None, now), "a read works");
        assert!(!again.is_due(Some(read + 1), now));
        assert_eq!(again.due(), Some(now + Duration::from_secs(5)));
    }
}
