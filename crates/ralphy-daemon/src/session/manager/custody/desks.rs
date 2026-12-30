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
    fn record_desk(&self, session: SessionId, desk: &str, name: Option<&str>) {
        let mut entries = self.entries();
        let of_session = |e: &&mut Entry| e.session == session && e.record.is_some();
        let Some(entry) = entries.iter_mut().find(of_session) else {
            return;
        };
        if entry.desk.as_deref() == Some(desk) && entry.name.as_deref() == name {
            return;
        }
        entry.desk = Some(desk.to_owned());
        entry.name = name.map(str::to_owned);
        drop(entries);
        self.write();
    }

    /// Remove the inactive consoles of the daemon `desk` that are not in
    /// `records`. Gives the sessions of the ones that started by themselves.
    fn closed_on(&self, desk: &str, records: &BTreeSet<String>) -> Vec<SessionId> {
        let of_desk = |e: &Entry| e.desk.as_deref() == Some(desk);
        self.remove(|e| e.ended && of_desk(e) && !e.is_in(records));
        let mut closed = Vec::new();
        for entry in self.entries().iter_mut().filter(|e| of_desk(e)) {
            let waited = std::mem::take(&mut entry.other_desks.unconfirmed);
            if waited && !entry.is_in(records) {
                closed.push(entry.session);
            }
        }
        closed
    }

    /// Keep that `desk` says Always on for the consoles of `on` only.
    fn keep_always_on(&self, desk: &str, on: &BTreeSet<String>) {
        let mut changed = false;
        for entry in self.entries().iter_mut() {
            let is_on = entry.is_in(on);
            changed |= entry.other_desks.say(desk, is_on);
        }
        if changed {
            self.write();
        }
    }

    /// Keep an ended entry only when its record is in `desk`, this daemon's own,
    /// or on the desk of another daemon. Another live daemon's record is left as
    /// it is.
    fn keep_only(&self, desk: &BTreeSet<&str>) {
        if self.writer_alive_elsewhere(live_root).is_some() {
            return;
        }
        let on_desk = |e: &Entry| e.record.as_deref().is_some_and(|r| desk.contains(r));
        self.remove(|e| e.ended && !on_desk(e) && e.elsewhere().is_none() && e.shell.is_none());
        self.keep_newest_of_other_desks();
        self.drop_marks(|e| !on_desk(e) && e.elsewhere().is_none());
    }

    /// The entries are in the order of their last start.
    fn keep_newest_of_other_desks(&self) {
        let of_other = |e: &Entry| e.ended && e.elsewhere().is_some();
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

/// What the desks of other daemons say of a console here.
#[derive(Debug, Default, Clone, serde::Serialize, serde::Deserialize)]
pub(super) struct OtherDesks {
    /// The daemons whose desk says that the console is Always on; the last
    /// answer of each holds while it is off (ADR-0083 D10).
    #[serde(default, skip_serializing_if = "BTreeSet::is_empty")]
    always_on_by: BTreeSet<String>,
    /// This daemon started the console by itself, and the desk that has it did
    /// not say yet that it still does.
    #[serde(skip)]
    unconfirmed: bool,
}

impl OtherDesks {
    /// The same for a new launch of the console.
    pub(super) fn confirmed(self) -> Self {
        Self {
            unconfirmed: false,
            ..self
        }
    }

    /// Keep whether `desk` says Always on. True when that is new.
    fn say(&mut self, desk: &str, on: bool) -> bool {
        if on {
            self.always_on_by.insert(desk.to_owned())
        } else {
            self.always_on_by.remove(desk)
        }
    }

    fn always_on(&self) -> bool {
        !self.always_on_by.is_empty()
    }
}

/// A console of another desk that this daemon starts by itself.
pub(crate) struct OfOtherDesk {
    pub(crate) record: DeskRecord,
    /// The daemon that has the desk.
    pub(crate) desk: String,
}

impl Entry {
    fn is_in(&self, records: &BTreeSet<String>) -> bool {
        self.record.as_ref().is_some_and(|r| records.contains(r))
    }

    /// The other daemon that this console is kept for: the one whose desk has
    /// it, else one that says Always on.
    fn elsewhere(&self) -> Option<&str> {
        let desk = self.desk.as_ref();
        desk.or_else(|| self.other_desks.always_on_by.first())
            .map(String::as_str)
    }

    /// What a start reads of the desk record, from what this daemon keeps.
    fn for_a_start(&self) -> Option<OfOtherDesk> {
        Some(OfOtherDesk {
            desk: self.elsewhere()?.to_owned(),
            record: DeskRecord {
                id: self.record.clone()?,
                repo: self.repo.clone(),
                agent: self.agent.clone(),
                kind: self.kind.clone(),
                checkout: self.checkout.clone(),
                console_name: self.name.clone(),
                always_on: self.other_desks.always_on(),
                ..DeskRecord::default()
            },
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
    /// `session`, which the operator named `name`.
    pub(crate) fn record_desk(&self, session: SessionId, desk: &str, name: Option<&str>) {
        self.custody.record_desk(session, desk, name);
    }

    /// The desk of the daemon `desk` has the records `records` now, and those of
    /// `always_on` are Always on, also a console that another desk has; an older
    /// daemon does not say which. A console of this desk with another record was
    /// closed there: an inactive one is removed, and one that this daemon started
    /// by itself ends. Any other running console stays: a list can be older than
    /// its launch.
    pub(crate) fn keep_of_desk(
        &self,
        desk: &str,
        records: &BTreeSet<String>,
        always_on: Option<&BTreeSet<String>>,
    ) {
        let closed = self.custody.closed_on(desk, records);
        if let Some(on) = always_on {
            self.custody.keep_always_on(desk, on);
        }
        for session in closed {
            tracing::info!(
                session,
                "closing a console: the desk that opened it closed it"
            );
            self.close(session);
        }
    }

    /// Whether the desk of another daemon says that the console of `record` is
    /// Always on.
    pub(crate) fn is_always_on_elsewhere(&self, record: &str) -> bool {
        let entries = self.custody.entries();
        let mut of_record = entries
            .iter()
            .filter(|e| e.record.as_deref() == Some(record));
        of_record.any(|e| e.other_desks.always_on())
    }

    /// Whether the record keeps `record` for the desk of another daemon.
    pub(crate) fn keeps_for_another_desk(&self, record: &str) -> bool {
        let entries = self.custody.entries();
        let mut of_record = entries
            .iter()
            .filter(|e| e.record.as_deref() == Some(record));
        of_record.any(|e| e.elsewhere().is_some())
    }

    /// The agent consoles of other desks that this daemon starts by itself: the
    /// Always on ones, then the ones still to start.
    pub(crate) fn to_start_for_other_desks(&self) -> Vec<OfOtherDesk> {
        let entries = self.custody.entries();
        let waits =
            |e: &&Entry| e.ended && e.kind == "agent" && (e.other_desks.always_on() || e.to_start);
        let (mut first, then): (Vec<_>, Vec<_>) = entries
            .iter()
            .filter(waits)
            .partition(|e| e.other_desks.always_on());
        first.extend(then);
        first.into_iter().filter_map(Entry::for_a_start).collect()
    }

    /// This daemon started the console of `record` by itself: the desk that has
    /// it did not hear of it.
    pub(crate) fn wait_for_its_desk(&self, record: &str) {
        let mut entries = self.custody.entries();
        let started = entries
            .iter_mut()
            .find(|e| e.record.as_deref() == Some(record));
        if let Some(entry) = started.filter(|e| e.desk.is_some()) {
            entry.other_desks.unconfirmed = true;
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
