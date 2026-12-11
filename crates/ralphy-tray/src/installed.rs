//! The installed binary: notice that an update put another file at its path,
//! and the command that starts the tray again from it (ADR-0097 D16).

use std::io::ErrorKind;
use std::path::{Path, PathBuf};
use std::time::SystemTime;

/// The hidden flag of `ralphy tray` that opens no window.
const NO_WINDOW: &str = "--no-window";

/// What tells one file at the installed path from the next.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
struct Identity {
    len: u64,
    modified: SystemTime,
}

impl Identity {
    /// The identity of the file at `path`; none when no file can be read there.
    fn of(path: &Path) -> Option<Self> {
        let read = std::fs::metadata(path).and_then(|meta| {
            Ok(Self {
                len: meta.len(),
                modified: meta.modified()?,
            })
        });
        match read {
            Ok(identity) => Some(identity),
            Err(e) if e.kind() == ErrorKind::NotFound => None,
            Err(e) => {
                tracing::warn!("reading the installed binary {}: {e}", path.display());
                None
            }
        }
    }
}

/// The file at the installed path when the tray started.
#[derive(Debug)]
pub(crate) struct Watch {
    path: PathBuf,
    at_start: Option<Identity>,
}

impl Watch {
    pub(crate) fn new(path: PathBuf) -> Self {
        let at_start = Identity::of(&path);
        Self { path, at_start }
    }

    pub(crate) fn path(&self) -> &Path {
        &self.path
    }

    /// Whether another file is at the installed path now. A missing file is no change.
    pub(crate) fn changed(&self) -> bool {
        Identity::of(&self.path).is_some_and(|now| Some(now) != self.at_start)
    }

    /// The program and the arguments that start the tray again from the installed path.
    pub(crate) fn restart_command(&self) -> (&Path, [&'static str; 2]) {
        (&self.path, restart_args())
    }
}

/// The arguments of the tray an update starts again: it opens no window.
fn restart_args() -> [&'static str; 2] {
    ["tray", NO_WINDOW]
}

#[cfg(test)]
mod tests;
