//! A `console` channel of the page socket that starts a session writes a
//! `console_launch` line in the audit log, and a take-over writes a
//! `console_takeover` line; a plain reattach and a refused one write none
//! (ADR-0074, amendment 2026-10-05). The device cookie rides on the upgrade of
//! the page socket. Each launch ends with one `console_end` line.
#![expect(
    clippy::tests_outside_test_module,
    reason = "an integration test crate is the test module"
)]
#![expect(
    clippy::disallowed_methods,
    reason = "nextest runs each test in its own process, so a test may change its environment"
)]

use std::time::{Duration, Instant};

use ralphy_daemon::auth::AuthState;
use ralphy_daemon::protocol::{self, Frame};
use ralphy_daemon::{registry, router};
use ralphy_pty::{CURSOR_POSITION_REPLY, CURSOR_POSITION_REQUEST};
use serde_json::json;
use tokio::io::{AsyncReadExt, AsyncWriteExt};
use tokio_tungstenite::tungstenite::client::IntoClientRequest;
use tokio_tungstenite::tungstenite::Message;

#[path = "support/page.rs"]
pub mod page;

use page::Channel as Ws;

async fn serve(dir: &std::path::Path) -> (u16, tokio::sync::watch::Sender<bool>) {
    static OVERRIDE: std::sync::Once = std::sync::Once::new();
    OVERRIDE.call_once(|| {
        std::env::set_var(
            "RALPHY_DAEMON_AGENT_OVERRIDE",
            env!("CARGO_BIN_EXE_session_test_child"),
        );
    });
    let registry_path = dir.join("repos.toml");
    let mut store = registry::RegistryStore::default();
    store.upsert("owner/workbench", &dir.to_string_lossy());
    registry::save_to(&store, &registry_path).expect("writing the registry");

    let listener = tokio::net::TcpListener::bind("127.0.0.1:0")
        .await
        .expect("the test port binds");
    let port = listener
        .local_addr()
        .expect("the test port has an address")
        .port();
    let (tx, rx) = tokio::sync::watch::channel(false);
    let app = router(
        None,
        registry_path,
        std::path::PathBuf::from("does-not-exist"),
        ralphy_daemon::StorePaths::default(),
        Instant::now(),
        rx,
        AuthState::localhost(),
    );
    tokio::spawn(async move {
        axum::serve(listener, app)
            .await
            .expect("the test server runs");
    });
    (port, tx)
}

async fn http(port: u16, method: &str, path: &str, cookie: &str) -> String {
    let mut stream = tokio::net::TcpStream::connect(("127.0.0.1", port))
        .await
        .expect("the test socket connects");
    let req = format!(
        "{method} {path} HTTP/1.1\r\nHost: 127.0.0.1:{port}\r\nCookie: {cookie}\r\n\
         Content-Length: 0\r\nConnection: close\r\n\r\n"
    );
    stream
        .write_all(req.as_bytes())
        .await
        .expect("the request is written");
    let mut reply = String::new();
    stream
        .read_to_string(&mut reply)
        .await
        .expect("the reply is read");
    reply
}

/// The `ralphy_device=…` pair the daemon sets on a first `/api` request.
async fn device_cookie(port: u16) -> String {
    let reply = http(port, "GET", "/api/session", "").await;
    reply
        .lines()
        .filter_map(|line| line.split_once(':'))
        .filter(|(name, _)| name.eq_ignore_ascii_case("set-cookie"))
        .map(|(_, value)| value.trim())
        .find(|value| value.starts_with("ralphy_device="))
        .ok_or_else(|| format!("a device cookie in {reply}"))
        .expect("this test needs the value")
        .split(';')
        .next()
        .expect("the reply sets a device cookie")
        .to_owned()
}

/// Open a `console` channel with `fields` on a page socket that carries
/// `cookie`. `Some` once its first frame came; `None` when the daemon refused
/// it (no frame, then `channel.closed` with reason `refused`).
async fn open(port: u16, fields: serde_json::Value, cookie: &str) -> Option<Ws> {
    let mut request = page::url(port)
        .into_client_request()
        .expect("the websocket request is valid");
    request.headers_mut().insert(
        "cookie",
        cookie.parse().expect("the cookie is a valid header value"),
    );
    let ws = page::connect_request(request).await;
    let mut channel = Ws::open(ws, "console", fields).await;
    let first = tokio::time::timeout(Duration::from_secs(10), async {
        loop {
            match channel.next().await {
                Some(Ok(Message::Binary(_))) => return Ok(true),
                Some(Ok(Message::Close(_))) | None => return Ok(false),
                Some(Ok(_)) => {}
                Some(Err(error)) => {
                    return Err(format!("the channel failed on the socket: {error:?}"))
                }
            }
        }
    })
    .await
    .expect("the daemon answers a console open within 10s")
    .expect("this test needs the socket to read");
    if first {
        return Some(channel);
    }
    assert_eq!(
        channel.closed_reason(),
        Some("refused"),
        "an open ends only as refused"
    );
    None
}

/// Close the channel and its page socket and wait for the daemon to answer
/// the close, so the writer slot is free before the next attach.
async fn close(mut ws: Ws) {
    ws.close(None).await.expect("the close is sent");
    let _drained = tokio::time::timeout(Duration::from_secs(5), async {
        while let Some(Ok(_)) = ws.next().await {}
    })
    .await;
}

async fn launched_id(port: u16, cookie: &str) -> u64 {
    let deadline = Instant::now() + Duration::from_secs(10);
    loop {
        let reply = http(port, "GET", "/api/sessions", cookie).await;
        let body = reply.split_once("\r\n\r\n").map_or("", |(_, b)| b);
        if let Ok(list) = serde_json::from_str::<serde_json::Value>(body) {
            if let Some(id) = list[0]["id"].as_u64() {
                return id;
            }
        }
        assert!(Instant::now() < deadline, "no session in {reply}");
        tokio::time::sleep(Duration::from_millis(100)).await;
    }
}

fn console_lines(dir: &std::path::Path) -> Vec<serde_json::Value> {
    let log = std::fs::read_to_string(dir.join("daemon-audit.jsonl")).unwrap_or_default();
    log.lines()
        .map(|line| serde_json::from_str::<serde_json::Value>(line).expect("the line is JSON"))
        .filter(|line| {
            line["event"]
                .as_str()
                .is_some_and(|e| e.starts_with("console_"))
        })
        .collect()
}

#[tokio::test]
async fn a_launch_and_a_takeover_are_recorded_and_a_reattach_is_not() {
    let dir = tempfile::tempdir().unwrap();
    let (port, _shutdown) = serve(dir.path()).await;
    let cookie = device_cookie(port).await;
    let device = cookie.split('.').nth(1).unwrap().to_owned();

    let launch = json!({ "repo": "owner/workbench", "agent": "claude", "holder": "tab-a" });
    let ws = open(port, launch, &cookie).await.expect("the launch opens");
    let id = launched_id(port, &cookie).await;
    close(ws).await;

    // A plain reattach by the same tab. The slot may still be closing.
    let mut reattach = open(port, json!({ "id": id, "holder": "tab-a" }), &cookie).await;
    let deadline = Instant::now() + Duration::from_secs(5);
    while reattach.is_none() && Instant::now() < deadline {
        tokio::time::sleep(Duration::from_millis(100)).await;
        reattach = open(port, json!({ "id": id, "holder": "tab-a" }), &cookie).await;
    }
    close(reattach.expect("the reattach opens")).await;

    let takeover = json!({ "id": id, "takeover": 1, "holder": "tab-b" });
    let takeover = open(port, takeover, &cookie)
        .await
        .expect("the take-over opens");
    close(takeover).await;

    // A reattach of an unknown console is refused.
    assert!(open(port, json!({ "id": 999_999 }), &cookie)
        .await
        .is_none());

    http(
        port,
        "POST",
        &format!("/api/sessions/close?id={id}"),
        &cookie,
    )
    .await;

    // The close writes its `console_end` line a moment later, or already did.
    let lines: Vec<serde_json::Value> = console_lines(dir.path())
        .into_iter()
        .filter(|l| l.get("event") != Some(&json!("console_end")))
        .collect();
    let kinds: Vec<&str> = lines.iter().map(|l| l["event"].as_str().unwrap()).collect();
    assert_eq!(kinds, ["console_launch", "console_takeover"], "{lines:#?}");
    let launch = &lines[0];
    assert_eq!(launch["session"], id);
    assert_eq!(launch["agent"], "claude");
    assert_eq!(launch["repo"], "owner/workbench");
    assert_eq!(launch["holder"], "tab-a");
    assert_eq!(launch["device"], device.as_str());
    assert_eq!(launch["actor"], "device");
    let takeover = &lines[1];
    assert_eq!(takeover["session"], id);
    assert_eq!(takeover["holder"], "tab-b");
    assert_eq!(takeover["device"], device.as_str());
}

fn terminal(data: &[u8]) -> Message {
    Message::Binary(
        protocol::encode(&Frame::Terminal {
            session: 1,
            data: data.to_vec(),
        })
        .into(),
    )
}

/// Read the console until its output holds `needle`, answering the cursor
/// request of a `ConPTY` start.
async fn read_until(ws: &mut Ws, needle: &str) {
    let mut seen = String::new();
    let found = tokio::time::timeout(Duration::from_secs(30), async {
        while let Some(Ok(message)) = ws.next().await {
            let Message::Binary(bytes) = message else {
                continue;
            };
            let Ok(Frame::Terminal { data, .. }) = protocol::decode(&bytes) else {
                continue;
            };
            if data
                .windows(CURSOR_POSITION_REQUEST.len())
                .any(|w| w == CURSOR_POSITION_REQUEST)
            {
                ws.send(terminal(CURSOR_POSITION_REPLY))
                    .await
                    .expect("the reply is sent");
            }
            seen.push_str(&String::from_utf8_lossy(&data));
            if seen.contains(needle) {
                return;
            }
        }
    })
    .await;
    assert!(found.is_ok(), "no {needle:?} in 30 s: {seen:?}");
}

/// Launch a console and wait until its child answers a line.
async fn launch(port: u16) -> Ws {
    let fields = json!({ "repo": "owner/workbench", "agent": "claude" });
    let mut ws = page::console(port, fields).await;
    ws.send(terminal(b"first\r"))
        .await
        .expect("the line is sent");
    read_until(&mut ws, "GOT:first").await;
    ws
}

/// The ids of the live consoles, oldest first.
async fn session_ids(port: u16) -> Vec<u64> {
    let reply = http(port, "GET", "/api/sessions", "").await;
    let body = reply.split_once("\r\n\r\n").map_or("", |(_, b)| b);
    let list: serde_json::Value = serde_json::from_str(body).expect("the list is JSON");
    let mut ids: Vec<u64> = list
        .as_array()
        .expect("the list is an array")
        .iter()
        .filter_map(|s| s.get("id").and_then(serde_json::Value::as_u64))
        .collect();
    ids.sort_unstable();
    ids
}

/// The `console_end` lines of the log, once there are `count`.
async fn end_lines(dir: &std::path::Path, count: usize) -> Vec<serde_json::Value> {
    let deadline = Instant::now() + Duration::from_secs(30);
    loop {
        let ends: Vec<serde_json::Value> = console_lines(dir)
            .into_iter()
            .filter(|l| l.get("event") == Some(&json!("console_end")))
            .collect();
        if ends.len() >= count || Instant::now() > deadline {
            return ends;
        }
        tokio::time::sleep(Duration::from_millis(50)).await;
    }
}

#[tokio::test]
async fn the_audit_log_has_a_console_end_line_for_each_launch() {
    let dir = tempfile::tempdir().expect("a temp dir");
    let (port, _shutdown) = serve(dir.path()).await;
    let mut exits = launch(port).await;
    let _closes = launch(port).await;
    let [exiting, closing] = *session_ids(port).await.as_slice() else {
        panic!("two consoles are live");
    };
    exits
        .send(terminal(b"exit 3\r"))
        .await
        .expect("the line is sent");
    let deadline = Instant::now() + Duration::from_secs(30);
    while session_ids(port).await.contains(&exiting) {
        assert!(Instant::now() < deadline, "the console ends within 30 s");
        tokio::time::sleep(Duration::from_millis(50)).await;
    }
    let close = format!("/api/sessions/close?id={closing}");
    http(port, "POST", &close, "").await;

    let mut ends = end_lines(dir.path(), 2).await;
    let field = |l: &serde_json::Value, key: &str| l.get(key).cloned();
    ends.sort_by_key(|l| field(l, "session").and_then(|s| s.as_u64()));
    let shown: Vec<serde_json::Value> = ends
        .iter()
        .map(|l| {
            let [s, r, e, c] = ["session", "repo", "exit_code", "cause"].map(|k| field(l, k));
            json!([s, r, e, c])
        })
        .collect();
    assert_eq!(
        shown,
        vec![
            json!([exiting, "owner/workbench", 3, "exited"]),
            json!([closing, "owner/workbench", null, "closed"]),
        ],
        "one end line for each launch: {ends:#?}"
    );
}
