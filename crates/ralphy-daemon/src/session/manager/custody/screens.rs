//! The saved screens of the custody record: one file per desk record, beside
//! the record (ADR-0083 D6).

use std::path::PathBuf;
use std::sync::PoisonError;

use super::{write_in_folder, Custody};
use crate::session::manager::SessionManager;
use crate::session::screen::{Screen, SCROLLBACK_LINES};
use crate::session::SessionId;

impl Custody {
    pub(super) fn delete_screen(&self, record: &str) {
        let Some(path) = self.screen_path(record) else {
            return;
        };
        match std::fs::remove_file(&path) {
            Ok(()) => {}
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => {}
            Err(error) => {
                tracing::warn!(file = %path.display(), "a saved screen was not deleted: {error}");
            }
        }
    }

    /// `<consoles>/<record>.screen`, or `None` without a path on disk or for a
    /// record id that is not a plain file name.
    fn screen_path(&self, record: &str) -> Option<PathBuf> {
        let plain = !record.is_empty()
            && record.len() <= 128
            && record
                .bytes()
                .all(|b| b.is_ascii_alphanumeric() || b == b'-' || b == b'_');
        let dir = self.path.as_deref()?.parent()?;
        plain.then(|| dir.join(format!("{record}.screen")))
    }

    /// Save each screen of `screens`, a session with its record, beside the
    /// record, mark its entry `screen`, then write the record once.
    pub(super) fn save_screens(&self, screens: &[(SessionId, String, Vec<u8>)]) {
        let mut saved = Vec::new();
        for (session, record, bytes) in screens {
            let Some(path) = self.screen_path(record) else {
                continue;
            };
            match write_in_folder(&path, bytes) {
                Ok(()) => saved.push(*session),
                Err(error) => tracing::warn!(
                    file = %path.display(),
                    "a console screen was not saved: {error:#}"
                ),
            }
        }
        for entry in self.entries().iter_mut() {
            entry.screen |= saved.contains(&entry.session);
        }
        self.write();
    }

    /// The text of the screen saved for `record`, or `None` when none was.
    pub(super) fn saved_screen_text(&self, record: &str) -> Option<String> {
        let path = self.screen_path(record)?;
        match std::fs::read(&path) {
            Ok(bytes) => screen_text(&bytes),
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => None,
            Err(error) => {
                tracing::warn!(file = %path.display(), "a saved screen is unreadable: {error}");
                None
            }
        }
    }
}

/// A saved screen: its size as `<rows> <cols>` on the first line, then its
/// snapshot, which rebuilds the screen in a fresh terminal of that size.
pub(super) fn screen_file(screen: &mut Screen) -> Vec<u8> {
    let (rows, cols) = screen.size();
    let mut bytes = format!("{rows} {cols}\n").into_bytes();
    bytes.extend(screen.snapshot());
    bytes
}

/// The text of a [`screen_file`], rendered through a fresh screen of its size.
fn screen_text(bytes: &[u8]) -> Option<String> {
    let newline = bytes.iter().position(|&b| b == b'\n')?;
    let (head, snapshot) = bytes.split_at(newline);
    let head = std::str::from_utf8(head).ok()?;
    let (rows, cols) = head.split_once(' ')?;
    let mut screen = Screen::new(rows.parse().ok()?, cols.parse().ok()?, SCROLLBACK_LINES);
    screen.feed(snapshot.get(1..)?);
    Some(screen.text())
}

impl SessionManager {
    /// Save the screen of every live console that has a window record into
    /// the custody record (ADR-0083 D6): the first step of a clean stop.
    pub(crate) fn save_screens(&self) {
        let sessions: Vec<_> = self
            .sessions
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .values()
            .cloned()
            .collect();
        let mut screens = Vec::new();
        for managed in sessions {
            let Some(record) = managed.info.record.clone() else {
                continue;
            };
            let mut kept = managed.kept.lock().unwrap_or_else(PoisonError::into_inner);
            if let Some(bytes) = kept.on_screen(screen_file) {
                screens.push((managed.info.id, record, bytes));
            }
        }
        self.custody.save_screens(&screens);
    }

    /// Save the screen of the console `id`, when it has a window record.
    pub(in crate::session::manager) fn save_screen_of(&self, id: SessionId) {
        let managed = self
            .sessions
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .get(&id)
            .cloned();
        let Some(managed) = managed else {
            return;
        };
        let Some(record) = managed.info.record.clone() else {
            return;
        };
        let mut kept = managed.kept.lock().unwrap_or_else(PoisonError::into_inner);
        if let Some(bytes) = kept.on_screen(screen_file) {
            drop(kept);
            self.custody.save_screens(&[(id, record, bytes)]);
        }
    }

    /// The text of the screen saved for the window record `record`, if any.
    pub(crate) fn saved_screen_text(&self, record: &str) -> Option<String> {
        self.custody.saved_screen_text(record)
    }
}

#[cfg(test)]
mod tests;
