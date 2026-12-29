//! `update.log`: what an update does, for the person who reads it later and for the command
//! that follows the update.

use std::fs::File;
use std::io::Write;
use std::path::Path;

use anyhow::{Context, Result};

pub(super) struct Log(File);

impl Log {
    pub(super) fn open(store: &Path) -> Result<Log> {
        // A computer that never ran a daemon has no store yet.
        std::fs::create_dir_all(store).with_context(|| format!("creating {}", store.display()))?;
        let path = ralphy_daemon::release::update_log_path_in(store);
        std::fs::OpenOptions::new()
            .create(true)
            .append(true)
            .open(&path)
            .map(Log)
            .with_context(|| format!("opening {}", path.display()))
    }

    pub(super) fn line(&mut self, line: &str) {
        if let Err(e) = writeln!(self.0, "{line}") {
            tracing::warn!(error = %e, "could not write the update log");
        }
    }
}

/// The lines of the log that this process has not read yet.
pub(super) struct Reader {
    path: std::path::PathBuf,
    read: usize,
}

impl Reader {
    /// From the end of the log as it is now.
    pub(super) fn from_here(store: &Path) -> Reader {
        let path = ralphy_daemon::release::update_log_path_in(store);
        let read = std::fs::read(&path).map_or(0, |text| text.len());
        Reader { path, read }
    }

    /// The whole lines written since the last call.
    pub(super) fn new_lines(&mut self) -> Vec<String> {
        let text = std::fs::read(&self.path).unwrap_or_default();
        let new = text.get(self.read..).unwrap_or_default();
        let whole = new.iter().rposition(|b| *b == b'\n').map_or(0, |at| at + 1);
        self.read += whole;
        let lines = String::from_utf8_lossy(new.get(..whole).unwrap_or_default());
        lines.lines().map(str::to_owned).collect()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_reader_gives_the_whole_lines_written_after_it_began() {
        let root = tempfile::tempdir().expect("a folder");
        let store = root.path().join("no-store-yet");
        let mut log = Log::open(&store).expect("the log makes its folder");
        log.line("an earlier update");
        let mut reader = Reader::from_here(&store);
        log.line("replaced");
        write!(log.0, "half").expect("half a line");
        assert_eq!(reader.new_lines(), ["replaced"]);
        log.line(" a line");
        assert_eq!(reader.new_lines(), ["half a line"]);
    }
}
