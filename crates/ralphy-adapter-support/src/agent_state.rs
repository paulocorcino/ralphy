//! The agent state from a status file that the vendor fills (ADR-0085 D2, D7,
//! D8): the parsed status line, the fold with memory that applies the D7
//! rules, and the tail and watcher that read the file while a child runs.
//!
//! The fold is vendor-neutral. Each adapter gives a map from one status line
//! to one [`Signal`]; the fold keeps the lead session, the state a `waiting`
//! replaced, and the tool use the `waiting` is for. The daemon keeps its own
//! copy of this fold (it imports no adapter crate, ADR-0059 §5), and the
//! vendor's shared mapping fixture pins the two copies equal.

use std::io::{Read, Seek, SeekFrom};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::Arc;
use std::thread::JoinHandle;
use std::time::Duration;

use anyhow::Context as _;

mod fold;

pub use fold::{Cause, Fold, MapFn, Observed, Signal, State, StatusLine, WaitKind};

/// The tail: reads what was appended since the last poll and folds each
/// complete line through `map`.
#[derive(Debug)]
pub struct Tail {
    path: PathBuf,
    offset: u64,
    carry: Vec<u8>,
    fold: Fold,
    map: MapFn,
}

impl Tail {
    pub fn new(path: PathBuf, map: MapFn) -> Self {
        Tail {
            path,
            offset: 0,
            carry: Vec::new(),
            fold: Fold::new(),
            map,
        }
    }

    /// The states that changed since the last poll, in order. A `waiting`
    /// with a new detail counts as a change (a second question is news); the
    /// same state with the same detail does not.
    pub fn poll(&mut self) -> Vec<Observed> {
        let mut out = Vec::new();
        for text in self.read_lines() {
            if let Some(line) = StatusLine::parse(text.trim()) {
                out.extend(self.fold.apply(&line, self.map));
            }
        }
        out
    }

    // The same read is in `ralphy-daemon/src/agent_state/tail.rs`, and it stays two copies:
    // the daemon imports no adapter crate (ADR-0059 §5).
    // jscpd:ignore-start
    /// The complete lines appended since the last read. A partial last line
    /// waits for its newline.
    fn read_lines(&mut self) -> Vec<String> {
        let mut lines = Vec::new();
        let Ok(mut file) = std::fs::File::open(&self.path) else {
            return lines;
        };
        if file.seek(SeekFrom::Start(self.offset)).is_err() {
            return lines;
        }
        let mut buf = Vec::new();
        let Ok(n) = file.read_to_end(&mut buf) else {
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

/// Tails a status file from a thread for as long as a child runs and emits
/// each state change. `start` truncates the file (a previous child's lines
/// are not this child's); `stop` takes the last look and joins. A file that
/// cannot be truncated fails `start`.
#[derive(Debug)]
pub struct Watcher {
    stop: Arc<AtomicBool>,
    handle: Option<JoinHandle<()>>,
    path: PathBuf,
}

impl Watcher {
    pub fn start(path: PathBuf, map: MapFn) -> anyhow::Result<Self> {
        std::fs::write(&path, b"").with_context(|| format!("resetting {}", path.display()))?;
        let stop = Arc::new(AtomicBool::new(false));
        let flag = Arc::clone(&stop);
        let tail = Tail::new(path.clone(), map);
        let handle = std::thread::spawn(move || watch(tail, &flag));
        Ok(Watcher {
            stop,
            handle: Some(handle),
            path,
        })
    }

    pub fn path(&self) -> &Path {
        &self.path
    }

    pub fn stop(mut self) {
        self.join();
    }

    fn join(&mut self) {
        self.stop.store(true, Ordering::SeqCst);
        if let Some(h) = self.handle.take() {
            // A panicked watcher thread has nothing to report; the run goes on.
            let _joined = h.join();
        }
    }
}

impl Drop for Watcher {
    fn drop(&mut self) {
        self.join();
    }
}

/// The watcher thread: poll every 500 ms and emit each change until `stop`
/// is set.
fn watch(mut tail: Tail, stop: &AtomicBool) {
    loop {
        let last = stop.load(Ordering::SeqCst);
        // After the stop, one last look: a turn end lands right before the
        // child exits, and the loop must not lose it to the join.
        for obs in tail.poll() {
            emit(&obs);
        }
        if last {
            break;
        }
        std::thread::sleep(Duration::from_millis(500));
    }
}

fn emit(obs: &Observed) {
    ralphy_core::emit::agent_state(obs.state.as_str(), &obs.ts, obs.detail.as_deref());
}

#[cfg(test)]
mod tests;
