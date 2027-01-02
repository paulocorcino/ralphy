//! A launch for a desk record continues the conversation that the record
//! keeps, unless it asks for a new one (ADR-0083 D1, D21).

use super::*;

/// A desk with the window `rec-1`, and an inactive console of it whose
/// conversation `c1` can continue.
fn inactive_console(dir: &std::path::Path) {
    inactive_consoles(dir, &[("rec-1", "claude", "c1")]);
}

/// A desk with one agent window per `(record, agent, conversation)`, and an
/// inactive console of each whose conversation can continue.
fn inactive_consoles(dir: &std::path::Path, consoles: &[(&str, &str, &str)]) {
    let window = |(id, agent, _): &(&str, &str, &str)| {
        serde_json::json!({
            "id": id, "kind": "agent", "repo": "owner/statelab", "agent": agent,
            "rect": { "left": 0, "top": 0, "width": 100, "height": 100 },
        })
    };
    let windows: Vec<_> = consoles.iter().map(window).collect();
    let desk = serde_json::json!({ "windows": windows, "fences": [] });
    let desk = serde_json::from_value(desk).expect("a desk");
    ralphy_daemon::desk::save_to(&desk, &dir.join("desk.toml")).expect("write the desk");
    let entry = |(n, (record, agent, id)): (usize, &(&str, &str, &str))| {
        serde_json::json!({
            "record": record, "session": n + 1, "repo": "owner/statelab", "agent": agent,
            "kind": "agent", "checkout": null, "environment": null, "root": null,
            "screen": false, "ended": true,
            "conversation": { "id": id, "can_continue": true },
        })
    };
    let entries: Vec<_> = consoles.iter().enumerate().map(entry).collect();
    let record = serde_json::json!({ "version": 1, "consoles": entries });
    std::fs::create_dir_all(dir.join("consoles")).expect("create the consoles folder");
    let custody = dir.join("consoles").join("custody.json");
    std::fs::write(custody, record.to_string()).expect("write the custody record");
}

/// The arguments of the console opened with `fields`, without spaces, then its
/// end.
async fn argv_of(port: u16, fields: serde_json::Value) -> String {
    let mut ws = page::console(port, fields).await;
    ws.send(terminal(b"argv\r"))
        .await
        .expect("send the argv request");
    let got = read_echo(&mut ws, |flat| flat.contains("ARGV:--")).await;
    ws.send(terminal(b"quit\r")).await.expect("send quit");
    wait_for_no_session(port).await;
    flatten(&got)
}

#[tokio::test]
async fn a_launch_for_a_record_continues_its_conversation_unless_it_asks_for_a_new_one() {
    let dir = tempfile::tempdir().expect("temp dir");
    inactive_console(dir.path());
    let (port, _store) = start_daemon(dir.path()).await;
    let launch =
        serde_json::json!({ "repo": "owner/statelab", "agent": "claude", "record": "rec-1" });

    let continued = argv_of(port, launch.clone()).await;
    assert!(continued.contains("ARGV:--resumec1--"), "{continued}");

    let mut new = launch;
    new["new"] = serde_json::json!(1);
    let started = argv_of(port, new).await;
    assert!(started.contains("ARGV:--session-id"), "{started}");
    assert!(!started.contains("--resume"), "{started}");
}

/// A Continue of each agent but Claude and Codex resumes the kept conversation
/// with the flag of its CLI, and a new launch does not (ADR-0083, amendments
/// of 2026-12-22 to 2027-01-02).
#[tokio::test]
async fn an_agent_continues_with_its_resume_flag() {
    let dir = tempfile::tempdir().expect("temp dir");
    inactive_consoles(
        dir.path(),
        &[
            ("rec-1", "antigravity", "agy-1"),
            ("rec-2", "opencode", "ses_o1"),
            ("rec-3", "copilot", "cop-1"),
            ("rec-4", "grok", "grok-1"),
        ],
    );
    // OpenCode reads the last word; Grok Build needs its name first.
    std::env::set_var("SESSION_TEST_CHILD_VERSION", "grok 2.3.2");
    // An agy launch prepares its root with `ralphy antigravity prepare-root`.
    std::env::set_var(
        "RALPHY_EXE_OVERRIDE",
        env!("CARGO_BIN_EXE_command_test_child"),
    );
    let (port, _store) = start_daemon(dir.path()).await;
    for (record, agent, resumed) in [
        ("rec-1", "antigravity", "--conversationagy-1"),
        ("rec-2", "opencode", "--sessionses_o1"),
        ("rec-3", "copilot", "--resumecop-1"),
        ("rec-4", "grok", "--resumegrok-1"),
    ] {
        let launch = serde_json::json!({
            "repo": "owner/statelab", "agent": agent, "record": record,
        });
        let continued = argv_of(port, launch.clone()).await;
        assert!(continued.contains(resumed), "{agent}: {continued}");
        let mut new = launch;
        new["new"] = serde_json::json!(1);
        let started = argv_of(port, new).await;
        assert!(!started.contains(resumed), "{agent}: {started}");
    }
}

/// A continued Codex launch starts with `resume <id>`, before its inline
/// hooks; a new one does not.
#[tokio::test]
async fn a_codex_console_continues_with_the_resume_subcommand() {
    let dir = tempfile::tempdir().expect("temp dir");
    inactive_consoles(dir.path(), &[("rec-1", "codex", "cx-1")]);
    let (port, store) = start_daemon(dir.path()).await;
    let launch = serde_json::json!({
        "repo": "owner/statelab", "agent": "codex", "record": "rec-1",
    });
    let argv_file = store.join("codex-argv.txt");
    let continued = argv_in_file(port, launch.clone(), &argv_file).await;
    assert!(continued.starts_with("ARGV:resume cx-1 --"), "{continued}");
    let mut new = launch;
    new["new"] = serde_json::json!(1);
    let started = argv_in_file(port, new, &argv_file).await;
    assert!(!started.contains("resume"), "{started}");
}

/// The arguments of the console opened with `fields`, read from `file`: a
/// Codex argv is too long for one line of the terminal. Then its end.
async fn argv_in_file(port: u16, fields: serde_json::Value, file: &std::path::Path) -> String {
    let mut ws = page::console(port, fields).await;
    let request = format!("argv-file {}\r", file.to_string_lossy());
    ws.send(terminal(request.as_bytes()))
        .await
        .expect("send the argv request");
    read_echo(&mut ws, |flat| flat.contains("ARGV-FILE:ok")).await;
    ws.send(terminal(b"quit\r")).await.expect("send quit");
    wait_for_no_session(port).await;
    std::fs::read_to_string(file).expect("read the argv file")
}

/// The status and the body of a POST to `path`.
async fn post(port: u16, path: &str) -> (String, String) {
    let mut sock = tokio::net::TcpStream::connect(("127.0.0.1", port))
        .await
        .expect("connect to the test server");
    let head = "Host: 127.0.0.1\r\nConnection: close\r\nContent-Length: 0";
    sock.write_all(format!("POST {path} HTTP/1.1\r\n{head}\r\n\r\n").as_bytes())
        .await
        .expect("send the request");
    let mut raw = String::new();
    sock.read_to_string(&mut raw).await.expect("read the reply");
    let (head, body) = raw.split_once("\r\n\r\n").expect("a reply with a head");
    let status = head.split_whitespace().nth(1).expect("a status");
    (status.to_owned(), body.to_owned())
}

/// The one live session: its id and record.
async fn live(port: u16) -> (u64, String) {
    let body = http_get(port, "/api/sessions").await;
    let rows: Vec<serde_json::Value> = serde_json::from_str(&body).expect("a session list");
    assert_eq!(rows.len(), 1, "{body}");
    let row = rows.first().expect("one live session");
    let record = row.get("record").and_then(serde_json::Value::as_str);
    let id = row.get("id").and_then(serde_json::Value::as_u64);
    (id.expect("an id"), record.unwrap_or("").to_owned())
}

/// The arguments of the live session `id`, read by a writer that joins it.
async fn argv_of_live(port: u16, id: u64) -> String {
    let mut ws = page::console(port, serde_json::json!({ "id": id })).await;
    ws.send(terminal(b"argv\r")).await.expect("ask the argv");
    flatten(&read_echo(&mut ws, |flat| flat.contains("ARGV:--")).await)
}

#[tokio::test]
async fn a_start_with_no_page_continues_or_starts_new_as_it_was_asked() {
    let dir = tempfile::tempdir().expect("temp dir");
    inactive_console(dir.path());
    let (port, _store) = start_daemon(dir.path()).await;
    let start =
        |record: &str, action: &str| format!("/api/sessions/start?record={record}&action={action}");

    assert_eq!(post(port, &start("rec-9", "continue")).await.0, "404");

    let (status, body) = post(port, &start("rec-1", "continue")).await;
    assert_eq!(
        (status.as_str(), body.as_str()),
        ("200", r#"{"started":true}"#)
    );
    let (first, record) = live(port).await;
    assert_eq!(record, "rec-1");
    let argv = argv_of_live(port, first).await;
    assert!(argv.contains("ARGV:--resumec1--"), "{argv}");

    assert_eq!(post(port, &start("rec-1", "continue")).await.0, "200");
    assert_eq!(live(port).await.0, first, "a live console is left as it is");

    assert_eq!(post(port, &start("rec-1", "start_new")).await.0, "200");
    let (second, _) = live(port).await;
    assert_ne!(second, first, "the last session ended");
    let argv = argv_of_live(port, second).await;
    assert!(argv.contains("ARGV:--session-id"), "{argv}");

    post(port, &format!("/api/sessions/close?id={second}")).await;
    wait_for_no_session(port).await;
    let (status, why) = post(port, &start("rec-1", "continue")).await;
    assert_eq!(status, "409", "a closed console keeps no conversation");
    assert!(why.contains("no conversation"), "{why}");
}
