//! The lines that go in one `containers.log` frame.

use std::time::Duration;

use ralphy_containers::LogLine;
use tokio::time::Instant;

/// The bytes of one frame (ADR-0105 D21).
const FRAME: usize = 64 * 1024;
/// Kept for the verb and the keys of the frame.
const AROUND_LINES: usize = 128;
/// Kept for the keys, the stream and the time of one line.
const AROUND_TEXT: usize = 128;
const ROOM: usize = FRAME - AROUND_LINES;
/// How long a line waits for others to go in its frame.
const EVERY: Duration = Duration::from_millis(100);

#[derive(Debug, Default)]
pub(super) struct Batch {
    lines: Vec<LogLine>,
    /// The bytes of `lines` in a frame, or a few more.
    size: usize,
    /// When the first of `lines` came.
    since: Option<Instant>,
}

impl Batch {
    /// Adds `lines`, and gives the frames that are full. A line too long for one
    /// frame goes on in the next.
    pub(super) fn add(&mut self, lines: &[LogLine]) -> Vec<Vec<LogLine>> {
        let mut full = Vec::new();
        for (part, size) in lines.iter().flat_map(parts) {
            if self.size + size > ROOM {
                full.push(self.take());
            }
            self.size += size;
            self.lines.push(part);
            self.since.get_or_insert_with(Instant::now);
        }
        full
    }

    pub(super) fn take(&mut self) -> Vec<LogLine> {
        self.size = 0;
        self.since = None;
        std::mem::take(&mut self.lines)
    }

    /// When the lines have to go; `None` while there are none.
    pub(super) fn due(&self) -> Option<Instant> {
        self.since.map(|since| since + EVERY)
    }
}

/// `line` in parts that each fit in a frame, with the size of each.
fn parts(line: &LogLine) -> Vec<(LogLine, usize)> {
    let mut parts = Vec::new();
    let mut size = AROUND_TEXT;
    let mut text = String::new();
    let part = |text: String| LogLine {
        text,
        at: line.at.clone(),
        stream: line.stream,
    };
    for letter in line.text.chars() {
        let more = size_in_json(letter);
        if size + more > ROOM {
            parts.push((part(std::mem::take(&mut text)), size));
            size = AROUND_TEXT;
        }
        size += more;
        text.push(letter);
    }
    parts.push((part(text), size));
    parts
}

/// The bytes of `letter` in a JSON string.
fn size_in_json(letter: char) -> usize {
    match letter {
        '"' | '\\' | '\n' | '\r' | '\t' | '\u{8}' | '\u{c}' => 2,
        '\0'..='\u{1f}' => 6,
        _ => letter.len_utf8(),
    }
}
