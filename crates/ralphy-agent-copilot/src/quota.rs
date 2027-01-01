//! The quota read-out of Copilot: `copilot --headless --stdio` answers the
//! JSON-RPC calls `ping` and `account.getQuota` with no session and no prompt.
//! Each message has a `Content-Length` header, as in LSP (ADR-0098, build note
//! of 2026-12-12). The read-out sends no other call.

use std::io::{self, BufRead, BufReader, Read, Write};
use std::path::Path;
use std::process::ChildStdin;
use std::process::{Child, Command, Stdio};
use std::sync::mpsc::{self, Receiver, RecvTimeoutError};
use std::time::{Duration, Instant};

use ralphy_core::quota::{QuotaFailure, QuotaLimit, QuotaReading, QuotaWindow};
use ralphy_time::Timestamp;
use serde::Deserialize;
use serde_json::{json, Map, Value};

/// The id of the `ping` call.
const PING_ID: u64 = 1;

/// The id of the `account.getQuota` call.
const QUOTA_ID: u64 = 2;

/// The largest message body that is read. A reply holds about 1 KB; a larger
/// body ends the read.
const MAX_BODY_BYTES: usize = 1024 * 1024;

/// The longest header line that is read.
const MAX_HEADER_BYTES: u64 = 1024;

/// How long the CLI may take to end after its stdin closes.
const EXIT_GRACE: Duration = Duration::from_secs(2);

/// The limits of the account the `copilot` at `program` is logged in to, read
/// by `<program> --headless --stdio` in `cwd`. The child is stopped at `limit`.
pub fn read_quota(
    program: &Path,
    cwd: &Path,
    limit: Duration,
) -> Result<QuotaReading, QuotaFailure> {
    let called_at = Timestamp::now();
    let deadline = Instant::now() + limit;
    let mut child = spawn(program, cwd)?;
    let reply = exchange(&mut child, deadline);
    stop(&mut child, deadline);
    reading_from_reply(&reply?, called_at)
}

fn spawn(program: &Path, cwd: &Path) -> Result<Child, QuotaFailure> {
    let mut cmd = Command::new(program);
    cmd.args(["--headless", "--stdio"])
        .current_dir(cwd)
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::null())
        // D8 of ADR-0041: no inherited token authenticates the child.
        .env_remove("COPILOT_GITHUB_TOKEN")
        .env_remove("GH_TOKEN")
        .env_remove("GITHUB_TOKEN");
    ralphy_proc_util::program_dir_on_path(&mut cmd);
    ralphy_proc_util::no_window(&mut cmd);
    ralphy_proc_util::own_process_group(&mut cmd);
    cmd.spawn().map_err(|e| {
        tracing::warn!("copilot: the quota read-out did not start: {e}");
        if e.kind() == io::ErrorKind::NotFound {
            QuotaFailure::NotInstalled
        } else {
            QuotaFailure::NoAnswer
        }
    })
}

/// The two calls of the read-out, and the body that answers the last one.
/// Stdin closes when this returns.
fn exchange(child: &mut Child, deadline: Instant) -> Result<String, QuotaFailure> {
    let (Some(mut stdin), Some(stdout)) = (child.stdin.take(), child.stdout.take()) else {
        return Err(QuotaFailure::NoAnswer);
    };
    let bodies = read_bodies(stdout);
    send(&mut stdin, PING_ID, "ping")?;
    wait_reply(&bodies, PING_ID, deadline)?;
    send(&mut stdin, QUOTA_ID, "account.getQuota")?;
    wait_reply(&bodies, QUOTA_ID, deadline)
}

fn send(stdin: &mut ChildStdin, id: u64, method: &str) -> Result<(), QuotaFailure> {
    let body = json!({"jsonrpc": "2.0", "id": id, "method": method, "params": {}}).to_string();
    write!(stdin, "Content-Length: {}\r\n\r\n{body}", body.len())
        .and_then(|()| stdin.flush())
        .map_err(|e| {
            tracing::warn!("copilot: the quota read-out could not write to the CLI: {e}");
            QuotaFailure::NoAnswer
        })
}

/// The message bodies of `stdout`, read on a thread so a wait can end at the
/// deadline. The thread ends with the pipe or at a broken message: then the
/// channel closes and the read fails.
fn read_bodies(stdout: impl Read + Send + 'static) -> Receiver<String> {
    let (tx, rx) = mpsc::channel();
    std::thread::spawn(move || {
        let mut reader = BufReader::new(stdout);
        while let Ok(Some(body)) = next_body(&mut reader) {
            if tx.send(body).is_err() {
                break;
            }
        }
    });
    rx
}

/// The next message body of `reader`, or `None` at the end of the input.
pub(crate) fn next_body(reader: &mut impl BufRead) -> io::Result<Option<String>> {
    let mut length = None;
    loop {
        let Some(line) = header_line(reader)? else {
            return Ok(None);
        };
        if line.is_empty() {
            break;
        }
        if let Some((name, value)) = line.split_once(':') {
            if name.trim().eq_ignore_ascii_case("content-length") {
                length = value.trim().parse::<usize>().ok();
            }
        }
    }
    let length = length
        .filter(|n| *n <= MAX_BODY_BYTES)
        .ok_or_else(|| io::Error::other("a message of the CLI has no usable length"))?;
    let mut body = vec![0; length];
    reader.read_exact(&mut body)?;
    Ok(Some(String::from_utf8_lossy(&body).into_owned()))
}

/// One header line without its line end, or `None` at the end of the input.
fn header_line(reader: &mut impl BufRead) -> io::Result<Option<String>> {
    let mut bytes = Vec::new();
    reader
        .by_ref()
        .take(MAX_HEADER_BYTES)
        .read_until(b'\n', &mut bytes)?;
    if bytes.is_empty() {
        return Ok(None);
    }
    if bytes.last() != Some(&b'\n') {
        return Err(io::Error::other("a header of the CLI is too long"));
    }
    let text = String::from_utf8_lossy(&bytes);
    Ok(Some(text.trim_end_matches(['\r', '\n']).to_owned()))
}

/// The first body that answers the call `id`; other bodies are skipped.
fn wait_reply(
    bodies: &Receiver<String>,
    id: u64,
    deadline: Instant,
) -> Result<String, QuotaFailure> {
    loop {
        let left = deadline.saturating_duration_since(Instant::now());
        let body = match bodies.recv_timeout(left) {
            Ok(body) => body,
            Err(RecvTimeoutError::Timeout) => return Err(QuotaFailure::TimedOut),
            Err(RecvTimeoutError::Disconnected) => return Err(QuotaFailure::NoAnswer),
        };
        if answers(&body, id) {
            return Ok(body);
        }
    }
}

/// Whether `body` is the reply to the call `id`.
fn answers(body: &str, id: u64) -> bool {
    match serde_json::from_str::<Value>(body) {
        Ok(value) => value.get("id").and_then(Value::as_u64) == Some(id),
        Err(_not_a_reply) => false,
    }
}

/// Lets the CLI end after its stdin closed, then stops its tree.
fn stop(child: &mut Child, deadline: Instant) {
    let grace_end = deadline.min(Instant::now() + EXIT_GRACE);
    ralphy_proc_util::end_or_kill_tree(child, grace_end);
}

/// The reading in the reply to `account.getQuota`, called at `called_at`. Only
/// the entries with a limit are kept, the most used first (D18); every other
/// field of the reply is dropped (D14). No such entry gives no limit.
pub(crate) fn reading_from_reply(
    body: &str,
    called_at: Timestamp,
) -> Result<QuotaReading, QuotaFailure> {
    // The parse error quotes the reply, so it is dropped (D10).
    let reply: Reply = serde_json::from_str(body).map_err(|_quotes_the_reply| {
        tracing::warn!("copilot: the quota read-out answered in a form Ralphy cannot read");
        QuotaFailure::Unreadable
    })?;
    let mut limits: Vec<QuotaLimit> = reply
        .result
        .quota_snapshots
        .into_iter()
        .filter_map(|(name, entry)| limit_of(name, &entry, called_at))
        .collect();
    limits.sort_by(|a, b| b.used_percent.total_cmp(&a.used_percent));
    Ok(QuotaReading { limits })
}

/// The limit of the entry `name`, or `None` when the entry has no limit.
/// `hasQuota` is not read: it is `false` both for an entry the plan does not
/// include and for a used-up one (measured 2026-12-20, chat at 200 of 200).
fn limit_of(name: String, entry: &Value, called_at: Timestamp) -> Option<QuotaLimit> {
    let entry = Entry::deserialize(entry).ok()?;
    if entry.is_unlimited_entitlement != Some(false) || entry.entitlement_requests? <= 0.0 {
        return None;
    }
    Some(QuotaLimit {
        group: Some(name),
        window: QuotaWindow::Other,
        minutes: None,
        used_percent: (100.0 - entry.remaining_percentage?).clamp(0.0, 100.0),
        resets_at: entry
            .reset_date
            .and_then(|text| ralphy_time::parse_rfc3339(&text).ok())
            .map(|(at, _)| at)
            .filter(|at| *at > called_at),
    })
}

#[derive(Deserialize)]
struct Reply {
    result: ReplyResult,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct ReplyResult {
    quota_snapshots: Map<String, Value>,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct Entry {
    entitlement_requests: Option<f64>,
    is_unlimited_entitlement: Option<bool>,
    remaining_percentage: Option<f64>,
    reset_date: Option<String>,
}

#[cfg(test)]
mod tests;
