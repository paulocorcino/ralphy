//! The logs of a container, as the engine gives them: a secret that a program
//! prints is not removed (ADR-0105 D17).

use std::future::ready;
use std::time::Duration;

use bollard::container::LogOutput;
use bollard::query_parameters::LogsOptions;
use futures_util::stream::{unfold, BoxStream, StreamExt as _};
use serde::Serialize;

use crate::{Engine, EngineError};

/// A line with no end is given out in parts of this size, in bytes.
const LONGEST: usize = 64 * 1024;
/// A time is shorter than this, in bytes.
const LONGEST_TIME: usize = 40;

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct LogLine {
    pub stream: LogStream,
    /// When the engine got the line, in its own words (RFC 3339).
    #[serde(skip_serializing_if = "Option::is_none")]
    pub at: Option<String>,
    /// Bytes that are not UTF-8 are the replacement character.
    pub text: String,
}

/// A container with a terminal has one stream, which is `Stdout` here.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "lowercase")]
pub enum LogStream {
    Stdout,
    Stderr,
}

impl Engine {
    /// The last `tail` lines of the container `id`, by default `Limits::log_tail` and
    /// at most `Limits::log_tail_most`, then each new one until the container ends.
    /// The stream has no time limit, and Podman 3.4
    /// answers nothing before the first line: only a `ping` tells a quiet
    /// container from an engine that is gone.
    pub fn follow_logs(
        &self,
        id: &str,
        timestamps: bool,
        tail: Option<usize>,
    ) -> BoxStream<'static, Result<Vec<LogLine>, EngineError>> {
        let limits = self.limits();
        let tail = tail.unwrap_or(limits.log_tail).min(limits.log_tail_most);
        let options = LogsOptions {
            follow: true,
            stdout: true,
            stderr: true,
            timestamps,
            tail: tail.to_string(),
            ..LogsOptions::default()
        };
        let docker = self.docker().clone().with_timeout(Duration::MAX);
        let chunks = docker.logs(id, Some(options)).boxed().fuse();
        let lines = Lines::new(timestamps);
        let read = unfold((chunks, lines), |(mut chunks, mut lines)| async move {
            let news = match chunks.next().await {
                Some(Ok(chunk)) => Ok(lines.add(chunk)),
                Some(Err(error)) => Err(EngineError::of(&error)),
                None => Ok(lines.rest()?),
            };
            Some((news, (chunks, lines)))
        });
        let is_news = |news: &Result<Vec<LogLine>, _>| !news.as_ref().is_ok_and(Vec::is_empty);
        read.filter(move |news| ready(is_news(news))).boxed()
    }
}

/// Makes lines of what the engine sends: a long line comes in parts.
#[derive(Debug)]
struct Lines {
    timestamps: bool,
    stdout: Vec<u8>,
    stderr: Vec<u8>,
}

impl Lines {
    fn new(timestamps: bool) -> Self {
        Self {
            timestamps,
            stdout: Vec::new(),
            stderr: Vec::new(),
        }
    }

    /// The lines that end in `chunk`.
    fn add(&mut self, chunk: LogOutput) -> Vec<LogLine> {
        // The text of a terminal is cut anywhere, so a part has no time of its own.
        let (stream, is_part_timed) = match &chunk {
            LogOutput::StdErr { .. } => (LogStream::Stderr, self.timestamps),
            LogOutput::StdOut { .. } => (LogStream::Stdout, self.timestamps),
            LogOutput::StdIn { .. } | LogOutput::Console { .. } => (LogStream::Stdout, false),
        };
        let held = match stream {
            LogStream::Stdout => &mut self.stdout,
            LogStream::Stderr => &mut self.stderr,
        };
        let bytes = chunk.into_bytes();
        let mut new: &[u8] = &bytes;
        if is_part_timed && !held.is_empty() {
            new = time(new).map_or(new, |(_, rest)| rest);
        }
        let mut done = Vec::new();
        for part in new.split_inclusive(|byte| *byte == b'\n') {
            held.extend_from_slice(part);
            if part.ends_with(b"\n") {
                done.push(line(stream, self.timestamps, &std::mem::take(held)));
            } else if held.len() >= LONGEST {
                let next = held.split_off(held.len() - unfinished(held));
                done.push(line(stream, self.timestamps, held));
                *held = next;
            }
        }
        done
    }

    /// What the last lines hold when the engine sends no more; `None` for nothing.
    fn rest(&mut self) -> Option<Vec<LogLine>> {
        let held = [
            (LogStream::Stdout, std::mem::take(&mut self.stdout)),
            (LogStream::Stderr, std::mem::take(&mut self.stderr)),
        ];
        let some = held.into_iter().filter(|(_, held)| !held.is_empty());
        let lines: Vec<_> = some
            .map(|(stream, held)| line(stream, self.timestamps, &held))
            .collect();
        (!lines.is_empty()).then_some(lines)
    }
}

fn line(stream: LogStream, timestamps: bool, bytes: &[u8]) -> LogLine {
    let bytes = bytes.strip_suffix(b"\n").unwrap_or(bytes);
    let bytes = bytes.strip_suffix(b"\r").unwrap_or(bytes);
    let timed = if timestamps { time(bytes) } else { None };
    let (at, text) = timed.map_or((None, bytes), |(at, text)| (Some(at.to_owned()), text));
    LogLine {
        stream,
        at,
        text: String::from_utf8_lossy(text).into_owned(),
    }
}

/// The time that the engine wrote before a line, and the line.
fn time(bytes: &[u8]) -> Option<(&str, &[u8])> {
    let end = bytes.iter().take(LONGEST_TIME).position(|b| *b == b' ')?;
    let (at, rest) = bytes.split_at_checked(end)?;
    let at = std::str::from_utf8(at).ok()?;
    at.parse::<jiff::Timestamp>().ok()?;
    Some((at, rest.get(1..)?))
}

/// How many bytes at the end of `bytes` are the start of a character whose other
/// bytes are still to come.
fn unfinished(bytes: &[u8]) -> usize {
    let is_start = |count: &usize| {
        let end = bytes.len().checked_sub(*count);
        let end = end.and_then(|at| bytes.get(at..)).unwrap_or_default();
        let read = std::str::from_utf8(end);
        end.first().is_some_and(|byte| *byte >= 0xC0)
            && read.is_err_and(|error| error.error_len().is_none())
    };
    (1..=3).find(is_start).unwrap_or(0)
}

#[cfg(test)]
mod tests;
