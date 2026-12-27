//! A fake container engine for tests: the Docker Engine API over standard input
//! and output, as an engine tunnel carries it (ADR-0105 D23).
//!
//! `--fixtures <folder>` holds the answers: `/v1.44/containers/json?all=true` is
//! read from `containers_json.json`, and `{{api}}` in it becomes the version of
//! `--api <1.N>`, and `{{call}}` a text that is new in each answer. As Docker
//! does, it refuses a newer version, `ping` included.
//! `<name>.<n>.json`, when it exists, is the answer number `n` of a path.
//! A start, a stop or a restart of a container that the folder has is done.
//! `--log <file>` gets one line per event, shared by every child of a test:
//! `open`, `<METHOD> <target>`, and `closed` when the client closes the pipes.
//!
//! - `--shells <name>,…` are the shells that each container has, `sh` when it is not
//!   given. An exec is the line `exec <n> <container> <body>` of the log.
//! - `--leaves <n>` is how many processes the cleanup of a shell leaves.
//! - `--runs <PATH>` really runs each exec of `sh` on this machine, with that `PATH`.
//! - `--delay <path>=<ms>` waits between the headers and the body of an answer.
//! - `--status <path>=<code>` answers that status, with the body `--says <text>`.
//! - `--silent-at <path>=<n>` never answers the request `n` of that path.
//! - `--events <file>` makes `/events` a stream of the lines that file gets while
//!   it is open. `streaming` in the log says that it is open, and the line `end`
//!   ends it.
//! - `--logs <file>` answers `/containers/<id>/logs` from the lines of that file,
//!   and with `follow` from those it gets later. `out <text>` and `err <text>` are
//!   a line, `part <text>` is one with no end, and `end` is the end of the
//!   container. With an API under 1.42 it answers as Podman 3.4 does: nothing,
//!   not even the headers, before the first line.
//! - `--ends-with <text>` writes that text to standard error and fails, as `wslc`
//!   does. A line `fail <text>` of the events does it while they are open.
//! - `--session <file>` answers the commands that a session of WSL containers
//!   runs: `sh` prints the file, and `kill <pid> …` is a line of the log.
//! - `--kill-fails <pid>,…` makes `kill` fail, and those processes are gone.
//! - `--outage <file>` is a state that a test changes: with `stopped` in the file
//!   each answer is a 500 with no body, with `busy` a 503 in words that are new
//!   each time, and with `silent` there is no answer.
//! - `--outlives <ms>` runs that long after the end of the input, and writes
//!   `still` to the log all that time.
//! - `--die-once <path>` ends at the first request of that path, with no answer.

use std::fs::OpenOptions;
use std::io::{self, BufRead, Read, Write};
use std::path::{Path, PathBuf};
use std::process::ExitCode;
use std::sync::mpsc::{self, Receiver, RecvTimeoutError, Sender};
use std::time::Duration;

// The binary of the daemon includes this file, so the folder is named.
#[path = "engine_test_child/exec.rs"]
mod exec;

pub(crate) fn main() -> ExitCode {
    let asked = Asked::read(std::env::args().skip(1));
    let command = std::env::args().skip_while(|word| word != "run").skip(1);
    let ended = match &asked.session {
        Some(session) => in_session(&asked, session, &command.collect::<Vec<_>>()),
        None => serve(&asked),
    };
    match ended {
        Ok(()) => ExitCode::SUCCESS,
        Err(_unread) => ExitCode::FAILURE,
    }
}

#[derive(Default)]
struct Asked {
    fixtures: PathBuf,
    log: PathBuf,
    api: String,
    delay: Option<(String, u64)>,
    status: Option<(String, u16)>,
    says: String,
    silent_at: Option<(String, usize)>,
    events: Option<PathBuf>,
    logs: Option<PathBuf>,
    die_once: Option<String>,
    ends_with: Option<String>,
    session: Option<PathBuf>,
    kill_fails: Option<String>,
    outage: Option<PathBuf>,
    outlives: u64,
    shells: Option<String>,
    leaves: u32,
    runs: Option<String>,
}

/// One request: `<METHOD> <target>` and its body.
#[derive(PartialEq, Eq)]
struct Request {
    line: String,
    body: Vec<u8>,
}

impl Asked {
    fn read(mut args: impl Iterator<Item = String>) -> Self {
        let mut asked = Self::default();
        while let (Some(flag), Some(value)) = (args.next(), args.next()) {
            match flag.as_str() {
                "--fixtures" => asked.fixtures = value.into(),
                "--log" => asked.log = value.into(),
                "--api" => asked.api = value,
                "--delay" => asked.delay = path_and_number(&value),
                "--status" => asked.status = path_and_number(&value),
                "--says" => asked.says = value,
                "--silent-at" => asked.silent_at = path_and_number(&value),
                "--events" => asked.events = Some(value.into()),
                "--logs" => asked.logs = Some(value.into()),
                "--die-once" => asked.die_once = Some(value),
                "--ends-with" => asked.ends_with = Some(value),
                "--session" => asked.session = Some(value.into()),
                "--kill-fails" => asked.kill_fails = Some(value),
                "--outage" => asked.outage = Some(value.into()),
                "--outlives" => asked.outlives = value.parse().unwrap_or(0),
                "--shells" => asked.shells = Some(value),
                "--leaves" => asked.leaves = value.parse().unwrap_or(0),
                "--runs" => asked.runs = Some(value),
                _ => {}
            }
        }
        asked
    }

    fn is_silent_at(&self, target: &str) -> bool {
        let (_, path) = split_version(target);
        let silent = self.silent_at.as_ref();
        self.outage_is("silent")
            || silent.is_some_and(|(at, n)| at == path && requests_of(&self.log, path) == *n)
    }

    fn refuses(&self, target: &str) -> bool {
        let (_, path) = split_version(target);
        self.status.as_ref().is_some_and(|(bad, _)| bad == path)
    }

    fn outage_is(&self, state: &str) -> bool {
        let file = self.outage.as_ref();
        let now = file.and_then(|file| std::fs::read_to_string(file).ok());
        now.is_some_and(|now| now == state)
    }

    fn dies_at(&self, target: &str) -> bool {
        let (_, path) = split_version(target);
        self.die_once.as_deref() == Some(path) && requests_of(&self.log, path) == 1
    }
}

fn path_and_number<T: std::str::FromStr>(value: &str) -> Option<(String, T)> {
    let (path, number) = value.split_once('=')?;
    Some((path.to_owned(), number.parse().ok()?))
}

/// Runs what `wslc system session run` got: a tunnel, or a command of a sweep.
fn in_session(asked: &Asked, session: &Path, command: &[String]) -> io::Result<()> {
    match command.split_first() {
        Some((program, _)) if program == "sh" => {
            note(&asked.log, "listed")?;
            io::stdout().write_all(&std::fs::read(session)?)
        }
        Some((program, processes)) if program == "kill" => {
            note(&asked.log, &format!("kill {}", processes.join(",")))?;
            match &asked.kill_fails {
                Some(gone) => fail_to_kill(session, gone),
                None => Ok(()),
            }
        }
        _ => serve(asked),
    }
}

/// Fails as `kill` does when the processes `gone` ended before it.
fn fail_to_kill(session: &Path, gone: &str) -> io::Result<()> {
    let gone: Vec<&str> = gone.split(',').collect();
    let listed = std::fs::read_to_string(session)?;
    let stays = |line: &&str| !gone.iter().any(|one| line.split(' ').next() == Some(one));
    let left: Vec<&str> = listed.lines().filter(stays).collect();
    std::fs::write(session, left.join("\n"))?;
    fail("No such process")
}

/// Runs on after the end of the input, as a program that hangs does.
fn outlive(asked: &Asked) -> io::Result<()> {
    let until = std::time::Instant::now() + Duration::from_millis(asked.outlives);
    while std::time::Instant::now() < until {
        note(&asked.log, "still")?;
        std::thread::sleep(Duration::from_millis(50));
    }
    Ok(())
}

/// Fails with `text` on standard error.
fn fail(text: &str) -> io::Result<()> {
    writeln!(io::stderr(), "{text}")?;
    Err(io::Error::other("asked to fail"))
}

fn serve(asked: &Asked) -> io::Result<()> {
    note(&asked.log, "open")?;
    if let Some(text) = &asked.ends_with {
        return fail(text);
    }
    let requests = requests_of_stdin();
    while let Ok(request) = requests.recv() {
        note(&asked.log, &request.line)?;
        let target = request.line.split(' ').nth(1).unwrap_or("/");
        if asked.dies_at(target) {
            return Ok(());
        }
        if asked.is_silent_at(target) {
            // The next request comes only if the client gave this one up.
            while requests.recv().is_ok() {}
            break;
        }
        if let Some(events) = asked.events.as_ref().filter(|_| is_events(target)) {
            stream(&asked.log, events, &requests)?;
            break;
        }
        if let Some(logs) = asked.logs.as_ref().filter(|_| is_logs(asked, target)) {
            follow(asked, logs, target, &requests)?;
            break;
        }
        if exec::is_start(target) && !asked.refuses(target) {
            exec::run(asked, split_version(target).1)?;
            break;
        }
        exec::keep(asked, split_version(target).1, &request.body)?;
        if !answer(asked, target, &requests)? {
            break;
        }
    }
    note(&asked.log, "closed")?;
    outlive(asked)
}

/// Writes one answer. `false` when the client closed the pipes during the delay.
fn answer(asked: &Asked, target: &str, requests: &Receiver<Request>) -> io::Result<bool> {
    let (version, path) = split_version(target);
    let (status, body) = body_of(asked, version, path);
    let mut out = io::stdout().lock();
    write!(
        out,
        "HTTP/1.1 {status} Fake\r\nContent-Type: application/json\r\nContent-Length: {}\r\n\r\n",
        body.len()
    )?;
    out.flush()?;
    if let Some((_, ms)) = asked.delay.as_ref().filter(|(slow, _)| slow == path) {
        let waited = requests.recv_timeout(Duration::from_millis(*ms));
        if waited == Err(RecvTimeoutError::Disconnected) {
            return Ok(false);
        }
    }
    out.write_all(&body)?;
    out.flush()?;
    Ok(true)
}

fn is_events(target: &str) -> bool {
    split_version(target).1 == "/events"
}

/// Sends the lines that `events` gets from now on, until the line `end` or until
/// the client closes the pipes.
fn stream(log: &Path, events: &Path, requests: &Receiver<Request>) -> io::Result<()> {
    let written = || std::fs::read_to_string(events).unwrap_or_default();
    let mut sent = written().len();
    let mut out = io::stdout().lock();
    write_stream_head(&mut out, "application/json")?;
    note(log, "streaming")?;
    while requests.recv_timeout(Duration::from_millis(10)) != Err(RecvTimeoutError::Disconnected) {
        let text = written();
        // A line without its end is still being written.
        let whole = text.rfind('\n').map_or(0, |end| end + 1);
        let new = text.get(sent..whole).unwrap_or_default();
        for line in new.lines() {
            if line == "end" {
                return Ok(());
            }
            if let Some(text) = line.strip_prefix("fail ") {
                return fail(text);
            }
            write_chunk(&mut out, format!("{line}\n").as_bytes())?;
        }
        out.flush()?;
        sent = sent.max(whole);
    }
    Ok(())
}

fn write_stream_head(out: &mut impl Write, content: &str) -> io::Result<()> {
    write!(
        out,
        "HTTP/1.1 200 Fake\r\nContent-Type: {content}\r\nTransfer-Encoding: chunked\r\n\r\n"
    )?;
    out.flush()
}

fn write_chunk(out: &mut impl Write, chunk: &[u8]) -> io::Result<()> {
    write!(out, "{:x}\r\n", chunk.len())?;
    out.write_all(chunk)?;
    out.write_all(b"\r\n")
}

/// Whether `target` is the logs of a container that the fixtures have.
fn is_logs(asked: &Asked, target: &str) -> bool {
    let (_, path) = split_version(target);
    let container = path.strip_suffix("/logs");
    container.is_some_and(|container| has_container(asked, container))
}

/// The container that `path` starts, stops or restarts.
fn operated(path: &str) -> Option<&str> {
    let (container, operation) = path.rsplit_once('/')?;
    ["start", "stop", "restart"]
        .contains(&operation)
        .then_some(container)
}

fn has_container(asked: &Asked, container: &str) -> bool {
    body_of(asked, None, &format!("{container}/json")).0 == 200
}

/// Sends the last lines of `logs` and those it gets later, until the line `end` or
/// until the client closes the pipes.
fn follow(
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
fn log_frame(line: &[u8], time: &[u8]) -> Vec<u8> {
    let at = line.iter().position(|byte| *byte == b' ');
    let (kind, text) = line.split_at(at.unwrap_or(line.len()));
    let text = text.get(1..).unwrap_or_default();
    let end: &[u8] = if kind == b"part" { b"" } else { b"\n" };
    let text = [time, text, end].concat();
    let length = u32::try_from(text.len()).unwrap_or(0).to_be_bytes();
    let stream = [if kind == b"err" { 2 } else { 1 }, 0, 0, 0];
    [&stream[..], &length, &text].concat()
}

fn body_of(asked: &Asked, version: Option<&str>, path: &str) -> (u16, Vec<u8>) {
    if asked.outage_is("stopped") {
        return (500, Vec::new());
    }
    if asked.outage_is("busy") {
        let busy = r#"{"message":"busy, call {{call}}"}"#;
        return (503, filled(asked, path, busy).into_bytes());
    }
    if let Some((_, status)) = asked.status.as_ref().filter(|(bad, _)| bad == path) {
        return (*status, asked.says.clone().into_bytes());
    }
    if version.is_some_and(|version| minor(version) > minor(&asked.api)) {
        return (400, br#"{"message":"client version is too new"}"#.to_vec());
    }
    if path == "/_ping" {
        return (200, b"OK".to_vec());
    }
    if operated(path).is_some_and(|container| has_container(asked, container)) {
        return (204, Vec::new());
    }
    if let Some(answer) = exec::answer(asked, path) {
        return answer;
    }
    let name = path.trim_start_matches('/').replace('/', "_");
    let number = requests_of(&asked.log, path);
    let files = [format!("{name}.{number}.json"), format!("{name}.json")];
    let mut found = files
        .iter()
        .filter_map(|file| std::fs::read_to_string(asked.fixtures.join(file)).ok());
    match found.next() {
        Some(text) => (200, filled(asked, path, &text).into_bytes()),
        None => (404, br#"{"message":"page not found"}"#.to_vec()),
    }
}

fn filled(asked: &Asked, path: &str, text: &str) -> String {
    let call = format!("{}-{}", std::process::id(), requests_of(&asked.log, path));
    text.replace("{{api}}", &asked.api)
        .replace("{{call}}", &call)
}

/// `/v1.44/info?x=y` as `1.44` and `/info`.
fn split_version(target: &str) -> (Option<&str>, &str) {
    let path = target.split('?').next().unwrap_or(target);
    let versioned = path.strip_prefix("/v").and_then(|rest| {
        let at = rest.find('/')?;
        let (version, path) = rest.split_at_checked(at)?;
        version.contains('.').then_some((Some(version), path))
    });
    versioned.unwrap_or((None, path))
}

fn minor(version: &str) -> u32 {
    let minor = version.split('.').nth(1);
    minor.and_then(|text| text.parse().ok()).unwrap_or(0)
}

/// The requests, read on a thread, so the end of the input is seen in a delay.
fn requests_of_stdin() -> Receiver<Request> {
    let (said, heard) = mpsc::channel();
    std::thread::spawn(move || read_requests(&said));
    heard
}

/// Sends each request, until the input ends.
fn read_requests(said: &Sender<Request>) {
    let mut input = io::stdin().lock();
    let mut head: Vec<String> = Vec::new();
    loop {
        let mut line = String::new();
        if !input.read_line(&mut line).is_ok_and(|read| read > 0) {
            return;
        }
        let line = line.trim_end();
        if !line.is_empty() {
            head.push(line.to_owned());
            continue;
        }
        let mut body = vec![0; body_length(&head)];
        let first = head.first().map(|line| line.rsplit_once(' '));
        let request = first.flatten().map_or("", |(request, _)| request);
        let line = request.to_owned();
        if input.read_exact(&mut body).is_err() || said.send(Request { line, body }).is_err() {
            return;
        }
        head.clear();
    }
}

fn body_length(head: &[String]) -> usize {
    let fields = head.iter().filter_map(|line| line.split_once(':'));
    let mut lengths = fields.filter(|(name, _)| name.eq_ignore_ascii_case("content-length"));
    let length = lengths.next().map(|(_, value)| value.trim().parse().ok());
    length.flatten().unwrap_or(0)
}

fn note(log: &Path, line: &str) -> io::Result<()> {
    let mut file = OpenOptions::new().create(true).append(true).open(log)?;
    file.write_all(format!("{line}\n").as_bytes())
}

/// The requests of `path` in the log, the ones of other tunnels too.
fn requests_of(log: &Path, path: &str) -> usize {
    let text = std::fs::read_to_string(log).unwrap_or_default();
    let targets = text.lines().filter_map(|line| line.split(' ').nth(1));
    targets
        .filter(|target| split_version(target).1 == path)
        .count()
}
