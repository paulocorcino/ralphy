//! The commands that the fake engine runs in a container. Each connection is a
//! process of its own, so the log holds what was made.

use std::io::{self, Write};

use serde_json::{json, Value};

use super::{has_container, log_frame, minor, note, Asked};

/// Whether `target` starts a command, whose answer is the raw stream.
pub(super) fn is_start(target: &str) -> bool {
    target.contains("/exec/") && target.ends_with("/start")
}

/// Writes the line of a command that `path` makes.
pub(super) fn keep(asked: &Asked, path: &str, body: &[u8]) -> io::Result<()> {
    let Some(container) = path.strip_suffix("/exec") else {
        return Ok(());
    };
    let line = format!("exec {} {container} ", made(asked).len() + 1);
    note(&asked.log, &(line + &String::from_utf8_lossy(body)))
}

/// The answer to the making of a command, or to the question for its end.
pub(super) fn answer(asked: &Asked, path: &str) -> Option<(u16, Vec<u8>)> {
    if let Some(container) = path.strip_suffix("/exec") {
        let id = json!({ "Id": made(asked).len().to_string() });
        return has_container(asked, container).then(|| (201, id.to_string().into_bytes()));
    }
    let id = path.strip_prefix("/exec/")?.strip_suffix("/json")?;
    let code = code_of(asked, &command(asked, id));
    let now = json!({ "Running": false, "ExitCode": code });
    Some((200, now.to_string().into_bytes()))
}

/// Whether the question of the client in `sh` finds `bash`.
fn code_of(asked: &Asked, command: &[String]) -> u8 {
    let asks_for_bash = command.get(2).is_some_and(|text| text.starts_with("bash "));
    if has_shell(asked, command) {
        u8::from(asks_for_bash && !has_shell(asked, &["bash".to_owned()]))
    } else {
        127
    }
}

/// Runs the command, as Podman 3.4 and Docker answer: a program that is not there
/// is a line of the error stream.
pub(super) fn run(asked: &Asked, path: &str) -> io::Result<()> {
    let id = path.trim_start_matches("/exec/").trim_end_matches("/start");
    let command = command(asked, id);
    let mut out = io::stdout().lock();
    write!(out, "HTTP/1.1 101 UPGRADED\r\nConnection: Upgrade\r\n")?;
    let content = if minor(&asked.api) < 42 {
        "raw-stream"
    } else {
        "multiplexed-stream"
    };
    write!(out, "Content-Type: application/vnd.docker.{content}\r\n")?;
    write!(out, "Upgrade: tcp\r\n\r\n")?;
    let printed = if let Some(path) = &asked.runs {
        let mut shell = std::process::Command::new("/bin/sh");
        let ran = shell.args(command.iter().skip(1)).env("PATH", path);
        format!("out {}", String::from_utf8_lossy(&ran.output()?.stdout))
    } else if !has_shell(asked, &command) {
        "err not found in $PATH".to_owned()
    } else if command.len() > 3 {
        out.write_all(&log_frame(b"out sessions 7 ", b""))?;
        format!("out left {}", asked.leaves)
    } else {
        return out.flush();
    };
    out.write_all(&log_frame(printed.as_bytes(), b""))?;
    out.flush()
}

fn has_shell(asked: &Asked, command: &[String]) -> bool {
    let shells = asked.shells.as_deref().unwrap_or("sh");
    let program = command.first();
    program.is_some_and(|program| shells.split(',').any(|shell| shell == program))
}

fn command(asked: &Asked, id: &str) -> Vec<String> {
    let made = made(asked);
    let made = made.iter().find(|line| line.split(' ').nth(1) == Some(id));
    let body = made.and_then(|line| line.splitn(4, ' ').nth(3));
    let body: Value = body.map_or(Value::Null, |body| {
        serde_json::from_str(body).unwrap_or_default()
    });
    let command = body.get("Cmd").cloned().unwrap_or_default();
    serde_json::from_value(command).unwrap_or_default()
}

/// The lines of the commands made so far.
fn made(asked: &Asked) -> Vec<String> {
    let log = std::fs::read_to_string(&asked.log).unwrap_or_default();
    let lines = log.lines().filter(|line| line.starts_with("exec "));
    lines.map(str::to_owned).collect()
}
