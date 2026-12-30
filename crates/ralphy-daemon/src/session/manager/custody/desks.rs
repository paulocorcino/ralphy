//! Which entries of the custody record stay, by the desk that has their record:
//! this daemon's, or the desk of a daemon that opened a console here (ADR-0083
//! amendment 2026-12-28 (2)), and what this daemon does for the consoles of the
//! other desks (amendment 2026-12-30).

use std::collections::BTreeSet;
use std::path::Path;

use super::orphans::live_root;
use super::{Custody, Entry};
use crate::desk::DeskRecord;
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
        self.drop_marks(|e| !on_desk(e) && e.desk.is_none());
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

/// What the desk of another daemon says of its console here.
#[derive(Debug, Default, Clone, Copy, serde::Serialize, serde::Deserialize)]
pub(super) struct OtherDesk {
    /// The console is Always on; the last answer holds while that daemon is off
    /// (ADR-0083 D10).
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    always_on: bool,
    /// This daemon started the console by itself, and the desk did not say yet
    /// that it still has it.
    #[serde(skip)]
    unconfirmed: bool,
}

impl OtherDesk {
    /// The same for a new launch of the console.
    pub(super) fn confirmed(self) -> Self {
        Self {
            unconfirmed: false,
            ..self
        }
    }
}

impl Entry {
    /// What a start reads of the desk record, from what this daemon keeps.
    fn as_desk_record(&self) -> Option<DeskRecord> {
        Some(DeskRecord {
            id: self.record.clone()?,
            repo: self.repo.clone(),
            agent: self.agent.clone(),
            kind: self.kind.clone(),
            checkout: self.checkout.clone(),
            console_name: self.name.clone(),
            always_on: self.other_desk.always_on,
            ..DeskRecord::default()
        })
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

    /// The desk of the daemon `desk` has the records `records` now, and those of
    /// `always_on` are Always on; an older daemon does not say which. A console
    /// with another record was closed there: an inactive one is removed, and one
    /// that this daemon started by itself ends. Any other running console stays:
    /// a list can be older than its launch.
    pub(crate) fn keep_of_desk(
        &self,
        desk: &str,
        records: &BTreeSet<String>,
        always_on: Option<&BTreeSet<String>>,
    ) {
        let of_desk = |e: &Entry| e.desk.as_deref() == Some(desk);
        let is_in =
            |e: &Entry, set: &BTreeSet<String>| e.record.as_ref().is_some_and(|r| set.contains(r));
        self.custody
            .remove(|e| e.ended && of_desk(e) && !is_in(e, records));
        let mut closed = Vec::new();
        let mut changed = false;
        for entry in self.custody.entries().iter_mut().filter(|e| of_desk(e)) {
            if entry.other_desk.unconfirmed && !is_in(entry, records) {
                closed.push(entry.session);
            }
            entry.other_desk.unconfirmed = false;
            let on = always_on.map_or(entry.other_desk.always_on, |set| is_in(entry, set));
            changed |= entry.other_desk.always_on != on;
            entry.other_desk.always_on = on;
        }
        for session in closed {
            tracing::info!(
                session,
                "closing a console: the desk that opened it closed it"
            );
            self.close(session);
        }
        if changed {
            self.custody.write();
        }
    }

    /// Whether the desk of another daemon says that the console of `record` is
    /// Always on.
    pub(crate) fn is_always_on_elsewhere(&self, record: &str) -> bool {
        let of_record = |e: &Entry| e.record.as_deref() == Some(record) && e.desk.is_some();
        let entries = self.custody.entries();
        entries
            .iter()
            .any(|e| of_record(e) && e.other_desk.always_on)
    }

    /// Whether the record keeps `record` for the desk of another daemon.
    pub(crate) fn keeps_for_another_desk(&self, record: &str) -> bool {
        let entries = self.custody.entries();
        let mut others = entries.iter().filter(|e| e.desk.is_some());
        others.any(|e| e.record.as_deref() == Some(record))
    }

    /// The agent consoles of other desks that this daemon starts by itself: the
    /// Always on ones, then the ones still to start.
    pub(crate) fn to_start_for_other_desks(&self) -> Vec<DeskRecord> {
        let entries = self.custody.entries();
        let waits = |e: &&Entry| {
            e.desk.is_some()
                && e.ended
                && e.kind == "agent"
                && (e.other_desk.always_on || e.to_start)
        };
        let (mut first, then): (Vec<_>, Vec<_>) = entries
            .iter()
            .filter(waits)
            .partition(|e| e.other_desk.always_on);
        first.extend(then);
        first
            .into_iter()
            .filter_map(Entry::as_desk_record)
            .collect()
    }

    /// This daemon started the console of `record` by itself: the desk that has
    /// it did not hear of it.
    pub(crate) fn wait_for_its_desk(&self, record: &str) {
        let mut entries = self.custody.entries();
        let started = entries
            .iter_mut()
            .find(|e| e.record.as_deref() == Some(record));
        if let Some(entry) = started.filter(|e| e.desk.is_some()) {
            entry.other_desk.unconfirmed = true;
        }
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
