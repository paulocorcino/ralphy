//! The shells in containers of the custody record (ADR-0105 D15): each one stays
//! in it until its processes in the container are gone.

use super::desks::OtherDesks;
use super::orphans::live_root;
use super::{ContainerShell, Custody, Entry};
use crate::session::SessionId;

/// Takes out what [`Custody::note_shell`] wrote for the console `session`.
pub(super) fn take_noted(entries: &mut Vec<Entry>, session: SessionId) -> Option<ContainerShell> {
    let noted = |e: &Entry| e.session == session && e.shell.is_some();
    let at = entries.iter().position(noted)?;
    entries.remove(at).shell
}

impl Custody {
    /// Write the shell that the console `session` starts now, before its client
    /// can start it.
    pub(in crate::session::manager) fn note_shell(
        &self,
        session: SessionId,
        shell: &ContainerShell,
    ) {
        self.entries().push(Entry {
            record: None,
            desk: None,
            session,
            repo: String::new(),
            agent: String::new(),
            kind: String::new(),
            checkout: None,
            environment: None,
            root: None,
            screen: false,
            ended: false,
            to_start: false,
            other_desks: OtherDesks::default(),
            name: None,
            conversation: None,
            idle_minutes: None,
            shell: Some(shell.clone()),
        });
        self.write();
    }

    /// Remove `shell`: none of its processes is left.
    pub(in crate::session::manager) fn forget_shell(&self, shell: &ContainerShell) {
        self.entries().retain(|e| e.shell.as_ref() != Some(shell));
        self.write();
    }

    /// The shells whose console ended and whose processes may still run. Those of
    /// another live daemon are its own.
    pub(in crate::session::manager) fn left_shells(&self) -> Vec<ContainerShell> {
        if self.writer_alive_elsewhere(live_root).is_some() {
            return Vec::new();
        }
        let entries = self.entries();
        let ended = entries.iter().filter(|e| e.ended);
        ended.filter_map(|e| e.shell.clone()).collect()
    }
}
