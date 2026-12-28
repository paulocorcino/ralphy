//! `wslc start <container>`, as WSL containers have it, for the fake engine.

use std::io;

use super::{fail, note, outlive, Asked};

/// Starts nothing: the log gets `wslc start <container>`. It fails in the words of
/// `--start-says`, and runs on for the time of `--outlives` before it ends well.
pub(super) fn start(asked: &Asked, container: &str) -> io::Result<()> {
    note(&asked.log, &format!("wslc start {container}"))?;
    match &asked.start_says {
        Some(text) => fail(text),
        None => outlive(asked),
    }
}
