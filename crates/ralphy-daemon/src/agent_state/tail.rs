//! The reader of a console's status file.

use std::io::{Read, Seek, SeekFrom};
use std::path::PathBuf;

/// The reader of a status file: the complete lines appended since its last
/// read. It folds nothing, so it can read while no lock on the state is held.
#[derive(Debug)]
pub struct Tail {
    path: PathBuf,
    /// The status file, kept open between reads.
    file: Option<std::fs::File>,
    offset: u64,
    carry: Vec<u8>,
    #[cfg(test)]
    opens: u32,
}

impl Tail {
    pub fn new(path: PathBuf) -> Self {
        Tail {
            path,
            file: None,
            offset: 0,
            carry: Vec::new(),
            #[cfg(test)]
            opens: 0,
        }
    }

    /// How many times this tail opened its file.
    #[cfg(test)]
    pub(crate) fn opens(&self) -> u32 {
        self.opens
    }

    /// Whether this tail holds its file open.
    #[cfg(test)]
    pub(crate) fn is_open(&self) -> bool {
        self.file.is_some()
    }

    /// Close the file, so the session's end can remove it.
    pub fn close(&mut self) {
        self.file = None;
    }

    /// The file, open at the offset. It is opened at the first read and kept
    /// open; the hooks only append, so a file shorter than the offset was cut,
    /// and it is opened again and read from the start.
    fn file_at_offset(&mut self) -> Option<&mut std::fs::File> {
        let offset = self.offset;
        let cut = |f: &std::fs::File| f.metadata().is_ok_and(|m| m.len() < offset);
        if self.file.as_ref().is_some_and(cut) {
            self.close();
            (self.offset, self.carry) = (0, Vec::new());
        }
        if self.file.is_none() {
            let mut file = std::fs::File::open(&self.path).ok()?;
            file.seek(SeekFrom::Start(self.offset)).ok()?;
            #[cfg(test)]
            {
                self.opens += 1;
            }
            self.file = Some(file);
        }
        self.file.as_mut()
    }

    // The same read is in `ralphy-adapter-support/src/agent_state.rs`, and it stays two copies: the
    // daemon imports no adapter crate (ADR-0059 §5).
    // jscpd:ignore-start
    /// The complete lines appended since the last read. A partial last line
    /// waits for its newline.
    pub fn read_lines(&mut self) -> Vec<String> {
        let mut lines = Vec::new();
        let Some(file) = self.file_at_offset() else {
            return lines;
        };
        let mut buf = Vec::new();
        let Ok(n) = file.read_to_end(&mut buf) else {
            // The position is unknown after a failed read: open again at the offset.
            self.close();
            return lines;
        };
        self.offset += u64::try_from(n).unwrap_or(u64::MAX);
        self.carry.extend_from_slice(&buf);
        while let Some(nl) = self.carry.iter().position(|b| *b == b'\n') {
            let line: Vec<u8> = self.carry.drain(..=nl).collect();
            if let Ok(text) = String::from_utf8(line) {
                lines.push(text);
            }
        }
        lines
    }
    // jscpd:ignore-end
}
