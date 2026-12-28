//! Which entries of the custody record stay, by the desk that has their record:
//! this daemon's, or the desk of a daemon that opened a console here (ADR-0083
//! amendment 2026-12-28 (2)).

use std::collections::BTreeSet;
use std::path::Path;

use super::orphans::live_root;
use super::{Custody, Entry};
use crate::session::manager::SessionManager;
use crate::session::SessionId;

/// The most ended consoles of other desks that a start keeps, four full desks:
/// a daemon that never comes back cannot say which of its consoles are closed.
const MOST_OF_OTHER_DESKS: usize = 120;

impl Custody {
    /// Remove each entry that `gone` picks, with its saved screen.
    pub(super) fn remove(&self, gone: impl Fn(&Entry) -> bool) {
        let mut entries = self.entries();
        let (out, kept): (Vec<_>, Vec<_>) = entries.drain(..).partition(gone);
        *entries = kept;
        drop(entries);
        if out.is_empty() {
            return;
        }
        for record in out.iter().filter_map(|e| e.record.as_deref()) {
            self.delete_screen(record);
        }
        self.write();
    }

    /// Remove the inactive console of `record` and its saved screen: the
    /// operator closed it. An entry that is not ended waits for its session's
    /// own close.
    fn forget_record(&self, record: &str) {
        let of_record = |e: &Entry| e.record.as_deref() == Some(record);
        if self.entries().iter().any(|e| of_record(e) && !e.ended) {
            return;
        }
        self.remove(of_record);
        // A screen can be left with no entry.
        self.delete_screen(record);
    }

    /// The record of the console `session` is on the desk of the daemon `desk`.
    fn record_desk(&self, session: SessionId, desk: &str) {
        let mut entries = self.entries();
        let of_session = |e: &&mut Entry| e.session == session && e.record.is_some();
        let Some(entry) = entries.iter_mut().find(of_session) else {
            return;
        };
        if entry.desk.as_deref() == Some(desk) {
            return;
        }
        entry.desk = Some(desk.to_owned());
        drop(entries);
        self.write();
    }

    /// Keep an ended entry only when its record is in `desk`, this daemon's own,
    /// or on the desk of another daemon. Another live daemon's record is left as
    /// it is.
    fn keep_only(&self, desk: &BTreeSet<&str>) {
        if self.writer_alive_elsewhere(live_root).is_some() {
            return;
        }
        let on_desk = |e: &Entry| e.record.as_deref().is_some_and(|r| desk.contains(r));
        self.remove(|e| e.ended && !on_desk(e) && e.desk.is_none() && e.shell.is_none());
        self.keep_newest_of_other_desks();
        // Only the daemon that has the desk starts its consoles.
        self.drop_marks(|e| !on_desk(e));
    }

    /// The entries are in the order of their last start.
    fn keep_newest_of_other_desks(&self) {
        let of_other = |e: &Entry| e.ended && e.desk.is_some();
        let sessions: Vec<SessionId> = {
            let entries = self.entries();
            let ended = entries.iter().filter(|e| of_other(e));
            ended.map(|e| e.session).collect()
        };
        let too_many = sessions.len().saturating_sub(MOST_OF_OTHER_DESKS);
        let oldest: BTreeSet<_> = sessions.into_iter().take(too_many).collect();
        self.remove(|e| of_other(e) && oldest.contains(&e.session));
    }
}

impl SessionManager {
    /// Remove the inactive consoles whose desk records `closed` the operator
    /// closed, with their saved screens.
    pub(crate) fn forget_closed(&self, closed: &[String]) {
        for record in closed {
            self.custody.forget_record(record);
        }
    }

    /// Keep that the desk of the daemon `desk` has the record of the console
    /// `session`.
    pub(crate) fn record_desk(&self, session: SessionId, desk: &str) {
        self.custody.record_desk(session, desk);
    }

    /// The desk of the daemon `desk` has the records `records` now: its inactive
    /// consoles with another record were closed there.
    pub(crate) fn keep_of_desk(&self, desk: &str, records: &BTreeSet<String>) {
        self.custody.remove(|e| {
            let listed = e.record.as_ref().is_some_and(|r| records.contains(r));
            e.ended && e.desk.as_deref() == Some(desk) && !listed
        });
    }

    /// At a daemon start: keep the inactive consoles of the desk at `path` and
    /// those of other daemons' desks. A desk that cannot be read keeps them all.
    pub(crate) fn keep_consoles_of(&self, path: &Path) {
        match crate::desk::load_from(path) {
            Ok(desk) => self
                .custody
                .keep_only(&desk.windows.iter().map(|w| w.id.as_str()).collect()),
            Err(e) => {
                tracing::warn!(error = %format!("{e:#}"), "inactive consoles: desk unreadable");
            }
        }
    }
}

#[cfg(test)]
mod tests;
