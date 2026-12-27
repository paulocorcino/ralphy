//! The log of a container, as the fake engine follows it.

use std::io::{self, Write as _};
use std::path::Path;
use std::sync::mpsc::{Receiver, RecvTimeoutError};
use std::time::Duration;

use super::{has_container, minor, note, split_version, write_chunk, write_stream_head};
use super::{Asked, Request};

/// Whether `target` is the logs of a container that the fixtures have.
pub(super) fn is_logs(asked: &Asked, target: &str) -> bool {
    let (_, path) = split_version(target);
    let container = path.strip_suffix("/logs");
    container.is_some_and(|container| has_container(asked, container))
}

/// Sends the last lines of `logs` and those it gets later, until the line `end` or
/// until the client closes the pipes.
pub(super) fn follow(
    asked: &Asked,
    logs: &Path,
    target: &str,
    requests: &Receiver<Request>,
) -> io::Result<()> {
    let query = target.split('?').nth(1).unwrap_or_default();
    let field = |name: &str| {
        let mut fields = query.split('&').filter_map(|field| field.split_once('='));
        fields.find(|(key, _)| *key == name).map(|(_, value)| value)
    };
    let tail = field("tail").and_then(|tail| tail.parse::<usize>().ok());
    let time = match field("timestamps") {
        Some("true") => "2026-12-20T10:00:00.123456789Z ",
        _ => "",
    };
    let is_podman = minor(&asked.api) < 42;
    let mut out = io::stdout().lock();
    if !is_podman {
        write_stream_head(&mut out, "application/vnd.docker.multiplexed-stream")?;
    }
    note(&asked.log, "following")?;
    let mut sent = None;
    while requests.recv_timeout(Duration::from_millis(10)) != Err(RecvTimeoutError::Disconnected) {
        let text = std::fs::read(logs).unwrap_or_default();
        // What comes after the last end of a line is still being written.
        let mut lines: Vec<&[u8]> = text.split(|byte| *byte == b'\n').collect();
        lines.pop();
        let all = lines.len();
        let old = sent.unwrap_or_else(|| all.saturating_sub(tail.unwrap_or(all)));
        if is_podman && sent.is_none() {
            if all == 0 {
                continue;
            }
            write_stream_head(&mut out, "application/octet-stream")?;
        }
        for line in lines.into_iter().skip(old) {
            if line == b"end" {
                out.write_all(b"0\r\n\r\n")?;
                return out.flush();
            }
            write_chunk(&mut out, &log_frame(line, time.as_bytes()))?;
        }
        out.flush()?;
        sent = Some(all);
    }
    Ok(())
}

/// One line as an engine sends it: the stream, the length and the text.
pub(super) fn log_frame(line: &[u8], time: &[u8]) -> Vec<u8> {
    let at = line.iter().position(|byte| *byte == b' ');
    let (kind, text) = line.split_at(at.unwrap_or(line.len()));
    let text = text.get(1..).unwrap_or_default();
    let end: &[u8] = if kind == b"part" { b"" } else { b"\n" };
    let text = [time, text, end].concat();
    let length = u32::try_from(text.len()).unwrap_or(0).to_be_bytes();
    let stream = [if kind == b"err" { 2 } else { 1 }, 0, 0, 0];
    [&stream[..], &length, &text].concat()
}
