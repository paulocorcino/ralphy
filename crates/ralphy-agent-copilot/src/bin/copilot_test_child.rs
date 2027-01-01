//! A fake `copilot --headless --stdio` for the quota read-out tests
//! (`tests/quota.rs`). Messages are JSON-RPC with a `Content-Length` header.
//! It writes its `PATH` to `path`, and appends `argv <args>` and the method of
//! each message to `calls.log` in its working directory. It answers `ping`,
//! and answers `account.getQuota` with the file `reply.json` of that
//! directory, under the id of the call. When the file `hang` exists there, it
//! reads and logs but never answers.

use std::fs;
use std::io::{BufRead, Write};

use serde_json::{json, Value};

fn main() {
    let path = std::env::var_os("PATH").expect("the read-out sets a PATH");
    fs::write("path", path.as_encoded_bytes()).expect("the test child can write its PATH");
    let args: Vec<String> = std::env::args().skip(1).collect();
    log(&format!("argv {}", args.join(" ")));
    let stdin = std::io::stdin();
    let mut reader = stdin.lock();
    while let Some(body) = next_body(&mut reader) {
        let request: Value = serde_json::from_str(&body).expect("the read-out sends JSON");
        let method = request.get("method").and_then(Value::as_str).unwrap_or("");
        log(method);
        if let Some(id) = request.get("id").cloned() {
            if std::path::Path::new("hang").exists() {
                continue;
            }
            answer(method, id);
        }
    }
}

/// The next body on stdin, or `None` at its end.
fn next_body(reader: &mut impl BufRead) -> Option<String> {
    let mut length = 0;
    loop {
        let mut line = String::new();
        if reader
            .read_line(&mut line)
            .expect("the test child reads stdin")
            == 0
        {
            return None;
        }
        let line = line.trim_end();
        if line.is_empty() {
            break;
        }
        if let Some(value) = line.strip_prefix("Content-Length:") {
            length = value.trim().parse().expect("the length is a number");
        }
    }
    let mut body = vec![0; length];
    reader
        .read_exact(&mut body)
        .expect("the body has its length");
    Some(String::from_utf8(body).expect("the body is UTF-8"))
}

fn answer(method: &str, id: Value) {
    let mut reply = match method {
        "ping" => json!({"jsonrpc": "2.0", "result": {"message": "pong", "protocolVersion": 4}}),
        "account.getQuota" => {
            let text = fs::read_to_string("reply.json").expect("the test writes reply.json");
            serde_json::from_str(&text).expect("reply.json is JSON")
        }
        _ => json!({"jsonrpc": "2.0", "error": {"code": -32601, "message": "unknown method"}}),
    };
    reply
        .as_object_mut()
        .expect("every reply is a JSON object")
        .insert("id".to_owned(), id);
    let body = reply.to_string();
    let mut out = std::io::stdout().lock();
    write!(out, "Content-Length: {}\r\n\r\n{body}", body.len()).expect("the test child writes");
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
