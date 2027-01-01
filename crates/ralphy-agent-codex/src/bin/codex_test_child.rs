//! A fake `codex app-server` for the quota read-out tests (`tests/quota.rs`).
//! It writes its pid to `pid` and its `PATH` to `path` in its working
//! directory, appends `argv <args>` and `stdin <line>` for each stdin line to
//! `calls.log` there, answers `initialize`, and answers
//! `account/rateLimits/read` with the file `reply.json` of its working
//! directory, under the id of the request. With a file `silent` in its working
//! directory it answers nothing and never ends.

use std::fs;
use std::io::{BufRead, Write};
use std::path::Path;
use std::time::Duration;

use serde_json::{json, Value};

fn main() {
    let path = std::env::var_os("PATH").expect("the read-out sets a PATH");
    fs::write("path", path.as_encoded_bytes()).expect("the test child can write its PATH");
    fs::write("pid", std::process::id().to_string()).expect("the test child can write its pid");
    let args: Vec<String> = std::env::args().skip(1).collect();
    log(&format!("argv {}", args.join(" ")));
    let silent = Path::new("silent").exists();
    for line in std::io::stdin().lock().lines() {
        let line = line.expect("the test child reads UTF-8 stdin");
        log(&format!("stdin {line}"));
        if !silent {
            answer(&line);
        }
    }
    if silent {
        loop {
            std::thread::sleep(Duration::from_secs(60));
        }
    }
}

/// The answer to one request line; a notification gets none.
fn answer(line: &str) {
    let request: Value = serde_json::from_str(line).expect("the read-out sends JSON lines");
    let Some(id) = request.get("id").cloned() else {
        return;
    };
    let mut reply = match request.get("method").and_then(Value::as_str) {
        Some("initialize") => json!({"result": {"userAgent": "codex-test-child"}}),
        Some("account/rateLimits/read") => {
            let text = fs::read_to_string("reply.json").expect("the test writes reply.json");
            serde_json::from_str(&text).expect("reply.json is JSON")
        }
        _ => json!({"error": {"code": -32601, "message": "unknown method"}}),
    };
    reply
        .as_object_mut()
        .expect("every reply is a JSON object")
        .insert("id".to_owned(), id);
    let mut out = std::io::stdout().lock();
    writeln!(out, "{reply}").expect("the test child can write stdout");
    out.flush().expect("the test child can flush stdout");
}

fn log(line: &str) {
    let mut file = fs::OpenOptions::new()
        .create(true)
        .append(true)
        .open("calls.log")
        .expect("the test child can open its log");
    writeln!(file, "{line}").expect("the test child can append");
}
