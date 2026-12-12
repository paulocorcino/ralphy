//! The quota read-out of Codex: `codex app-server` answers the JSON-RPC
//! request `account/rateLimits/read` with no model call (ADR-0098 D2). The
//! read-out never sends a request that starts a thread or a turn.

use std::io::{BufRead, BufReader, Read, Write};
use std::path::Path;
use std::process::{Child, ChildStdin, Command, Stdio};
use std::sync::mpsc::{self, Receiver, RecvTimeoutError};
use std::time::{Duration, Instant};

use ralphy_core::quota::{QuotaFailure, QuotaLimit, QuotaReading, QuotaWindow};
use serde::Deserialize;
use serde_json::{json, Value};

/// The id of the `initialize` request.
const INITIALIZE_ID: u64 = 1;

/// The id of the `account/rateLimits/read` request.
const READ_ID: u64 = 2;

/// The length of the 5-hour window, in minutes.
const FIVE_HOUR_MINUTES: u32 = 300;

/// The length of the weekly window, in minutes.
const WEEK_MINUTES: u32 = 10_080;

/// The longest line of the app-server that is read. A reply holds a few
/// hundred bytes; a longer line ends the read.
const MAX_LINE_BYTES: u64 = 1024 * 1024;

/// How long the app-server may take to end after its stdin closes.
const EXIT_GRACE: Duration = Duration::from_secs(2);

/// How often the end of the app-server is checked during [`EXIT_GRACE`].
const EXIT_POLL: Duration = Duration::from_millis(50);

/// The limits of the account the `codex` at `program` is logged in to, read by
/// `<program> app-server` in `cwd`. The child is stopped at `limit`.
pub fn read_quota(
    program: &Path,
    cwd: &Path,
    limit: Duration,
) -> Result<QuotaReading, QuotaFailure> {
    let deadline = Instant::now() + limit;
    let mut child = spawn(program, cwd)?;
    let reply = exchange(&mut child, deadline);
    stop(&mut child, deadline);
    reading_from_reply(&reply?)
}

fn spawn(program: &Path, cwd: &Path) -> Result<Child, QuotaFailure> {
    let mut cmd = Command::new(program);
    cmd.arg("app-server")
        .current_dir(cwd)
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::null());
    ralphy_proc_util::no_window(&mut cmd);
    ralphy_proc_util::own_process_group(&mut cmd);
    cmd.spawn().map_err(|e| {
        tracing::warn!("codex: the quota read-out did not start: {e}");
        if e.kind() == std::io::ErrorKind::NotFound {
            QuotaFailure::NotInstalled
        } else {
            QuotaFailure::NoAnswer
        }
    })
}

/// The three lines of the read-out, and the line that answers the last one.
/// Stdin closes when this returns.
fn exchange(child: &mut Child, deadline: Instant) -> Result<String, QuotaFailure> {
    let (Some(mut stdin), Some(stdout)) = (child.stdin.take(), child.stdout.take()) else {
        return Err(QuotaFailure::NoAnswer);
    };
    let lines = read_lines(stdout);
    let initialize = json!({
        "id": INITIALIZE_ID,
        "method": "initialize",
        "params": {"clientInfo": {"name": "ralphy", "version": env!("CARGO_PKG_VERSION")}},
    });
    send(&mut stdin, &initialize)?;
    wait_reply(&lines, INITIALIZE_ID, deadline)?;
    send(&mut stdin, &json!({"method": "initialized"}))?;
    send(
        &mut stdin,
        &json!({"id": READ_ID, "method": "account/rateLimits/read"}),
    )?;
    wait_reply(&lines, READ_ID, deadline)
}

/// The lines of `stdout`, read on a thread so a wait can end at the deadline.
/// The thread ends with the pipe, or at a line longer than [`MAX_LINE_BYTES`]:
/// then the channel closes and the read fails.
fn read_lines(stdout: impl Read + Send + 'static) -> Receiver<String> {
    let (tx, rx) = mpsc::channel();
    std::thread::spawn(move || {
        let mut reader = BufReader::new(stdout);
        while let Ok(Some(line)) = next_line(&mut reader, MAX_LINE_BYTES) {
            if tx.send(line).is_err() {
                break;
            }
        }
    });
    rx
}

/// The next line of `reader` without its line end, or `None` at the end of
/// the input. A line of more than `max` bytes is an error, and at most
/// `max + 1` bytes of it are held.
fn next_line(reader: &mut impl BufRead, max: u64) -> std::io::Result<Option<String>> {
    let mut bytes = Vec::new();
    reader
        .by_ref()
        .take(max + 1)
        .read_until(b'\n', &mut bytes)?;
    if bytes.is_empty() {
        return Ok(None);
    }
    if bytes.last() != Some(&b'\n') && u64::try_from(bytes.len()).is_ok_and(|n| n > max) {
        return Err(std::io::Error::other(
            "a line of the app-server is too long",
        ));
    }
    let text = String::from_utf8_lossy(&bytes);
    Ok(Some(text.trim_end_matches(['\r', '\n']).to_owned()))
}

fn send(stdin: &mut ChildStdin, message: &Value) -> Result<(), QuotaFailure> {
    writeln!(stdin, "{message}")
        .and_then(|()| stdin.flush())
        .map_err(|e| {
            tracing::warn!("codex: the quota read-out could not write to the CLI: {e}");
            QuotaFailure::NoAnswer
        })
}

/// The first line that answers the request `id`; other lines are skipped.
fn wait_reply(
    lines: &Receiver<String>,
    id: u64,
    deadline: Instant,
) -> Result<String, QuotaFailure> {
    loop {
        let left = deadline.saturating_duration_since(Instant::now());
        let line = match lines.recv_timeout(left) {
            Ok(line) => line,
            Err(RecvTimeoutError::Timeout) => return Err(QuotaFailure::TimedOut),
            Err(RecvTimeoutError::Disconnected) => return Err(QuotaFailure::NoAnswer),
        };
        if answers(&line, id) {
            return Ok(line);
        }
    }
}

/// Whether `line` is the reply to the request `id`. A line that is not JSON
/// is not a reply.
fn answers(line: &str, id: u64) -> bool {
    match serde_json::from_str::<Value>(line) {
        Ok(value) => value.get("id").and_then(Value::as_u64) == Some(id),
        Err(_not_a_reply) => false,
    }
}

/// Lets the app-server end after its stdin closed, then stops its tree.
fn stop(child: &mut Child, deadline: Instant) {
    let grace_end = deadline.min(Instant::now() + EXIT_GRACE);
    while Instant::now() < grace_end {
        match child.try_wait() {
            Ok(Some(_)) => break,
            Ok(None) => std::thread::sleep(EXIT_POLL),
            Err(e) => {
                tracing::debug!("codex: the quota read-out could not check its child: {e}");
                break;
            }
        }
    }
    ralphy_proc_util::kill_tree(child);
}

/// The reading in the reply to `account/rateLimits/read`. Only the windows are
/// kept: the account id and every other field are dropped (D14).
fn reading_from_reply(line: &str) -> Result<QuotaReading, QuotaFailure> {
    // The parse error quotes the reply, so it is dropped (D10).
    let reply: Reply = serde_json::from_str(line).map_err(|_quotes_the_reply| {
        tracing::warn!("codex: the quota read-out answered in a form Ralphy cannot read");
        QuotaFailure::Unreadable
    })?;
    let windows = [
        reply.result.rate_limits.primary,
        reply.result.rate_limits.secondary,
    ];
    let limits = windows.into_iter().flatten().map(limit_of);
    Ok(QuotaReading {
        limits: limits.collect::<Result<_, _>>()?,
    })
}

fn limit_of(window: RateWindow) -> Result<QuotaLimit, QuotaFailure> {
    let resets_at = window.resets_at.map(ResetsAt::timestamp).transpose()?;
    Ok(QuotaLimit {
        group: None,
        window: window_of(window.window_duration_mins),
        minutes: window.window_duration_mins,
        used_percent: window.used_percent,
        resets_at,
    })
}

/// A window is known by its length, never by its place in the reply (D17).
fn window_of(minutes: Option<u32>) -> QuotaWindow {
    match minutes {
        Some(FIVE_HOUR_MINUTES) => QuotaWindow::FiveHour,
        Some(WEEK_MINUTES) => QuotaWindow::Weekly,
        _ => QuotaWindow::Other,
    }
}

#[derive(Deserialize)]
struct Reply {
    result: ReplyResult,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct ReplyResult {
    rate_limits: RateLimits,
}

#[derive(Deserialize)]
struct RateLimits {
    primary: Option<RateWindow>,
    secondary: Option<RateWindow>,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct RateWindow {
    used_percent: f64,
    window_duration_mins: Option<u32>,
    resets_at: Option<ResetsAt>,
}

/// A reset time as Unix seconds or as RFC 3339 text.
#[derive(Deserialize)]
#[serde(untagged)]
enum ResetsAt {
    Seconds(i64),
    Text(String),
}

impl ResetsAt {
    fn timestamp(self) -> Result<ralphy_time::Timestamp, QuotaFailure> {
        match self {
            Self::Seconds(secs) => ralphy_time::Timestamp::from_second(secs)
                .map_err(|_out_of_range| QuotaFailure::Unreadable),
            Self::Text(text) => ralphy_time::parse_rfc3339(&text)
                .map(|(at, _)| at)
                .map_err(|_quotes_the_reply| QuotaFailure::Unreadable),
        }
    }
}

#[cfg(test)]
mod tests;
