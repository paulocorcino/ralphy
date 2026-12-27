//! A shell in a container: a console that ends with its page, and the end of its
//! processes in the container.

use std::path::Path;
use std::time::{Duration, Instant};

use ralphy_containers::{EngineKind, EngineSearch, Limits, Programs, TunnelCommand};
use ralphy_containers::{TunnelMarker, WslContainers};
use ralphy_daemon::auth::{AuthPolicy, AuthState};
use ralphy_daemon::epoch::SessionEpoch;
use ralphy_daemon::protocol::{self, Frame};
use serde_json::{json, Value};
use tokio_tungstenite::tungstenite::client::IntoClientRequest as _;
use tokio_tungstenite::tungstenite::Message;

use crate::detail::database;
use crate::live::{listen, next, wait_until, DOCKER, PATIENCE};
use crate::lost::{Lines, Outage};
use crate::page::{self, Channel};
use crate::{later, Daemon, Fake};

/// What `ConPTY` asks its terminal before a child runs.
const CURSOR_QUERY: &str = "\u{1b}[6n";

/// A search that finds `engine` and has a program that writes to its log.
/// An engine behind a tunnel is one of WSL containers.
pub(crate) fn search(engine: &Fake) -> EngineSearch {
    search_without_program(engine).with_programs(program(engine))
}

fn program(engine: &Fake) -> Programs {
    let log = engine.log.path().join("calls.log");
    let client = TunnelCommand::new(
        env!("CARGO_BIN_EXE_session_test_child"),
        ["container-client".into(), log.into_os_string()],
    );
    Programs::default().with(EngineKind::WslContainers, client)
}

fn search_without_program(engine: &Fake) -> EngineSearch {
    EngineSearch::of([engine.place()], Daemon::patient(&Limits::default()))
}

pub(crate) fn open(engine: &str, container: &str) -> Value {
    json!({ "console": 1, "engine_shell": { "engine": engine, "container": container } })
}

/// What the page shows until `needle`, as the terminal of a page: it answers the
/// query of `ConPTY`.
pub(crate) async fn shown_until(page: &mut Channel, needle: &str) -> String {
    let mut shown = String::new();
    let read = async {
        while !shown.contains(needle) {
            let message = page.next().await.expect("the channel is open");
            let Message::Binary(bytes) = message.expect("the page socket reads") else {
                continue;
            };
            let frame = protocol::decode(&bytes).expect("a well-formed frame");
            let Frame::Terminal { data, .. } = frame else {
                continue;
            };
            let text = String::from_utf8_lossy(&data);
            if text.contains(CURSOR_QUERY) {
                type_in(page, b"\x1b[1;1R").await;
            }
            shown.push_str(&text);
        }
    };
    let read = tokio::time::timeout(PATIENCE, read).await;
    assert!(read.is_ok(), "not in time: {needle}");
    shown
}

pub(crate) async fn type_in(page: &mut Channel, data: &[u8]) {
    let frame = Frame::Terminal {
        session: 0,
        data: data.to_vec(),
    };
    let message = Message::Binary(protocol::encode(&frame).into());
    page.send(message).await.expect("the page types");
}

/// A shell in the container `database` whose client runs, and its session.
async fn opened(port: u16) -> (Channel, u64) {
    let mut page = page::console(port, open(DOCKER, &database())).await;
    let session = next(&mut page, "session-open", PATIENCE).await;
    let session = session.expect("the shell opens");
    let id = session.get("session").and_then(Value::as_u64);
    shown_until(&mut page, "READY").await;
    (page, id.expect("a session has an ID"))
}

pub(crate) fn custody(daemon: &Daemon) -> Value {
    let file = daemon.store.path().join("consoles").join("custody.json");
    let text = std::fs::read_to_string(file).expect("the record is there");
    serde_json::from_str(&text).expect("the record is JSON")
}

/// The commands that the engine ran, as the log numbers them.
fn execs(engine: &Fake) -> Vec<Value> {
    let log = engine.log();
    let lines = log.lines().filter(|line| line.starts_with("exec "));
    let bodies = lines.filter_map(|line| line.splitn(4, ' ').nth(3));
    bodies
        .map(|body| serde_json::from_str(body).expect("a body is JSON"))
        .collect()
}

#[tokio::test]
async fn the_client_ends_before_the_cleanup() {
    let engine = Fake::new("docker", "1.44");
    let daemon = Daemon::searching(search(&engine), AuthState::localhost());
    let port = listen(&daemon).await;
    let (mut page, id) = opened(port).await;
    type_in(&mut page, b"a").await;
    wait_until("the client reads", || engine.count("client typed 97") == 1).await;

    let token = custody(&daemon)["consoles"][0]["shell"]["token"].clone();
    let token = token.as_str().expect("the record has the token").to_owned();
    let marker = format!("-e RALPHY_SHELL={token} {} sh", database());
    assert!(engine.log().contains(&marker), "{}", engine.log());
    let (_, list) = daemon.get("/api/sessions", None).await;
    assert_eq!(list[0]["ephemeral"], true, "{list}");
    assert_eq!(list[0].get("record"), None, "{list}");

    let close = axum::http::Request::post(format!("/api/sessions/close?id={id}"))
        .header("host", "127.0.0.1")
        .body(axum::body::Body::empty());
    let (_, closed) = daemon.send(close).await;
    assert_eq!(closed["closed"], true, "{closed}");
    let end = next(&mut page, "session-end", PATIENCE).await;
    assert_eq!(end.expect("the page hears it")["reason"], "child-exited");

    let made = execs(&engine);
    assert_eq!(
        made.len(),
        2,
        "the choice of shell and one cleanup: {made:?}"
    );
    assert_eq!(made[1]["Cmd"][4], token);
    let log = engine.log();
    let cleanup = log.find("exec 2 ").expect("the cleanup is in the log");
    let after = log.get(cleanup..).expect("the log is ASCII");
    assert!(!after.contains("client "), "the client still ran: {after}");
    let typed = log.lines().filter(|line| line.starts_with("client typed "));
    assert_eq!(typed.count(), 1, "only the page types");
    assert_eq!(custody(&daemon)["consoles"], json!([]));
}

#[tokio::test]
async fn a_failed_cleanup_is_told_to_the_page() {
    let engine = Fake::new("docker", "1.44").with("--leaves", "1");
    let daemon = Daemon::searching(search(&engine), AuthState::localhost());
    let port = listen(&daemon).await;
    let (mut page, _) = opened(port).await;
    type_in(&mut page, b"quit\r").await;
    shown_until(&mut page, "The shell may still run in the container.").await;
    let end = next(&mut page, "session-end", PATIENCE).await;
    assert_eq!(end.expect("the page hears it")["cause"], "exited");
    let kept = &custody(&daemon)["consoles"][0]["shell"]["container"];
    assert_eq!(kept, &json!(database()), "the next start tries again");
}

#[test]
fn the_words_of_a_failed_cleanup_are_for_the_page_and_not_for_the_console() {
    Lines::of_every_thread(tracing::Level::TRACE, words_of_a_failed_cleanup);
}

async fn words_of_a_failed_cleanup(lines: Lines) {
    let words = "OCI runtime exec failed: /proc/self/fd: no such file";
    let engine = Fake::new("docker", "1.44").with("--status", "/exec/2/start=500");
    let engine = engine.with("--says", &json!({ "message": words }).to_string());
    let daemon = Daemon::searching(search(&engine), AuthState::localhost());
    let port = listen(&daemon).await;
    let (mut page, id) = opened(port).await;
    let machine = with_bearer(port, "peer-token").await;
    let watch = json!({ "id": id, "watch": 1 });
    let mut machine = Channel::open(machine, "console", watch).await;
    let joined = next(&mut machine, "session-open", PATIENCE).await;
    assert!(joined.is_some(), "a machine client watches the shell");

    type_in(&mut page, b"quit\r").await;
    let shown = shown_until(&mut page, "may still run in the container.").await;
    assert!(!shown.contains("OCI"), "{shown}");
    let end = next(&mut page, "session-end", PATIENCE).await;
    let end = end.expect("the page hears it");
    assert_eq!(end.get("engine_text"), Some(&json!(words)));
    let end = next(&mut machine, "session-end", PATIENCE).await;
    let end = end.expect("the machine client hears it");
    assert_eq!(end.get("engine_text"), None, "{end}");
    let log = lines.text();
    assert!(log.contains("may still run"), "the log has the failure");
    assert!(!log.contains("OCI"), "{log}");
}

#[tokio::test]
async fn a_container_with_no_shell_says_so_and_starts_nothing() {
    let engine = Fake::new("docker", "1.44").with("--shells", "none");
    let daemon = Daemon::searching(search(&engine), AuthState::localhost());
    let port = listen(&daemon).await;
    let mut page = page::console(port, open(DOCKER, &database())).await;
    let end = next(&mut page, "session-end", PATIENCE).await;
    let end = end.expect("a refused launch is told why");
    assert_eq!(end["message"], "this container has no shell", "{end}");
    assert_eq!(end["failure"]["code"], "containers-no-shell");
    assert_eq!(end["engine_text"], "not found in $PATH");

    let made = execs(&engine).len();
    later(6).await;
    tokio::time::sleep(Duration::from_millis(200)).await;
    assert_eq!(execs(&engine).len(), made, "there is nothing to end");
    assert!(!engine.log().contains("client "), "no client started");
    let (_, list) = daemon.get("/api/sessions", None).await;
    assert_eq!(list, json!([]));
}

#[tokio::test]
async fn the_next_try_of_a_cleanup_searches_for_the_engine_again() {
    let outage = Outage::new();
    let engine = outage.of(Fake::new("docker", "1.44"));
    let daemon = Daemon::searching(search(&engine), AuthState::localhost());
    let port = listen(&daemon).await;
    let (mut page, _) = opened(port).await;
    outage.is("stopped");
    daemon.get("/api/containers?local=1&fresh=1", None).await;
    type_in(&mut page, b"quit\r").await;
    let shown = shown_to_the_end(&mut page).await;
    assert!(shown.contains("may still run"), "{shown}");
    assert_ne!(custody(&daemon)["consoles"], json!([]), "it is kept");

    outage.is("");
    tokio::time::sleep(Duration::from_millis(100)).await;
    later(5).await;
    let is_empty = || custody(&daemon)["consoles"] == json!([]);
    wait_until("the next try ends it", is_empty).await;
}

/// What the page shows from now to the end of its session.
async fn shown_to_the_end(page: &mut Channel) -> String {
    let mut shown = String::new();
    let read = async {
        while let Some(message) = page.next().await {
            let Message::Binary(bytes) = message.expect("the page socket reads") else {
                continue;
            };
            let frame = protocol::decode(&bytes).expect("a well-formed frame");
            if let Frame::Terminal { data, .. } = frame {
                shown.push_str(&String::from_utf8_lossy(&data));
            } else if matches!(frame, Frame::Command(command) if command.verb == "session-end") {
                break;
            }
        }
    };
    let read = tokio::time::timeout(PATIENCE, read).await;
    assert!(read.is_ok(), "the session has no end: {shown}");
    shown
}

#[tokio::test]
async fn a_cleanup_waits_for_an_engine_that_answers_after_the_search() {
    let engine = Fake::new("docker", "1.44").with("--delay", "/version=2500");
    let wsl = WslContainers::new(engine.command(), TunnelMarker::new("now"));
    let limits = Limits {
        search: Duration::from_secs(1),
        tunnel_health: Duration::from_secs(30),
        ..Limits::default()
    };
    let search = EngineSearch::of([], limits)
        .with_wsl_containers(wsl)
        .with_programs(program(&engine));
    let daemon = Daemon::searching(search, AuthState::localhost());
    let port = listen(&daemon).await;
    let found = async || daemon.containers().await["daemons"][0]["engines"] != json!([]);
    let until = Instant::now() + PATIENCE;
    while !found().await {
        assert!(Instant::now() < until, "the engine never answers");
        tokio::time::sleep(Duration::from_millis(50)).await;
    }
    let shells = [opened(port).await, opened(port).await].map(|(_page, id)| id);
    let opens = || engine.asked("/version");
    let searches = opens();
    for (id, age, searched) in [(shells[0], 0, false), (shells[1], 61, true)] {
        later(age).await;
        let mut page = page::console(port, json!({ "id": id, "takeover": 1 })).await;
        type_in(&mut page, b"quit\r").await;
        let shown = shown_to_the_end(&mut page).await;
        assert!(!shown.contains("may still run"), "{age} s: {shown}");
        assert_eq!(opens() > searches, searched, "{age} s: a new search");
    }
    assert_eq!(custody(&daemon)["consoles"], json!([]));
}

/// The store of a daemon that died with a shell in the container `database`, one
/// for each engine and token.
fn store_with(shells: &[(&str, &str)]) -> tempfile::TempDir {
    let store = tempfile::tempdir().expect("this test needs a temp dir");
    let entry = |(session, (engine, token)): (usize, &(&str, &str))| {
        json!({
            "record": null, "session": session, "repo": "~", "agent": "shell",
            "kind": "console", "checkout": null, "environment": null, "root": null,
            "screen": false,
            "shell": { "engine": engine, "container": database(), "token": token },
        })
    };
    let left: Vec<Value> = shells.iter().enumerate().map(entry).collect();
    write(
        &store.path().join("consoles").join("custody.json"),
        &json!({ "version": 1, "consoles": left }),
    );
    store
}

#[tokio::test]
async fn a_left_shell_whose_first_try_fails_is_tried_again() {
    let engine = Fake::new("docker", "1.44").with("--status", "/exec/1/start=500");
    let store = store_with(&[(DOCKER, &"0a".repeat(16))]);
    let daemon = Daemon::over(store, search(&engine), AuthState::localhost());
    daemon.containers().await;
    let checked = format!("GET /v1.44/containers/{}/json", database());
    wait_until("the first try failed", || engine.count(&checked) == 1).await;
    tokio::time::sleep(Duration::from_millis(100)).await;
    assert_ne!(custody(&daemon)["consoles"], json!([]), "it is kept");

    later(5).await;
    let is_empty = || custody(&daemon)["consoles"] == json!([]);
    wait_until("the next try ends it", is_empty).await;
    assert_eq!(execs(&engine).len(), 2, "one more try");
}

#[tokio::test]
async fn a_shell_left_by_a_dead_daemon_is_cleaned_up() {
    let (own, other) = ("0a".repeat(16), "0b".repeat(16));
    let store = store_with(&[(DOCKER, &own), ("another", &other)]);
    let engine = Fake::new("docker", "1.44");
    let daemon = Daemon::over(store, search(&engine), AuthState::localhost());
    let (_, list) = daemon.get("/api/sessions", None).await;
    assert_eq!(list, json!([]), "it is no console again");
    assert_eq!(engine.log(), "", "no page asked for an engine");

    daemon.containers().await;
    let tokens = || {
        let all = custody(&daemon)["consoles"].as_array().cloned();
        let all = all.unwrap_or_default().into_iter();
        all.map(|e| e["shell"]["token"].clone()).collect::<Vec<_>>()
    };
    wait_until("the shell is forgotten", || tokens().len() == 1).await;
    assert_eq!(tokens(), [json!(other)], "its engine did not answer");
    let made = execs(&engine);
    assert_eq!(made.len(), 1, "one cleanup: {made:?}");
    assert_eq!(made[0]["Cmd"][4], own);
}

fn write(file: &Path, content: &Value) {
    std::fs::create_dir_all(file.parent().expect("a file is in a folder"))
        .and_then(|()| std::fs::write(file, content.to_string()))
        .expect("the file is written");
}

#[tokio::test]
async fn an_engine_without_its_program_offers_no_shell() {
    let engine = Fake::new("docker", "1.44");
    let rows = [
        (
            search_without_program(&engine),
            json!({ "state": "no-program", "program": "wslc" }),
        ),
        (search(&engine), json!({ "state": "ready" })),
    ];
    for (search, wanted) in rows {
        let daemon = Daemon::searching(search, AuthState::localhost());
        let reply = daemon.containers().await;
        assert_eq!(reply["daemons"][0]["engines"][0]["shell"], wanted);
    }

    let daemon = Daemon::searching(search_without_program(&engine), AuthState::localhost());
    let port = listen(&daemon).await;
    let message = refused(page::console(port, open(DOCKER, &database())).await).await;
    assert_eq!(
        message,
        [
            "containers-no-program",
            "wslc is not installed on this computer"
        ]
    );
    assert_eq!(execs(&engine).len(), 0, "the container is not asked");
}

/// The page socket of a client that sends a bearer token.
pub(crate) async fn with_bearer(port: u16, token: &str) -> page::Ws {
    let request = page::url(port).into_client_request();
    let mut request = request.expect("the URL is well formed");
    let token = format!("Bearer {token}").parse().expect("a header value");
    request.headers_mut().insert("authorization", token);
    page::connect_request(request).await
}

/// The code and the message of the refused open of `page`.
pub(crate) async fn refused(mut page: Channel) -> [String; 2] {
    let end = next(&mut page, "session-end", PATIENCE).await;
    let end = end.expect("a refused launch is told why");
    let field = |name: &str| end.get(name).and_then(Value::as_str);
    assert_eq!(field("reason"), Some("refused"), "{end}");
    let code = end.pointer("/failure/code").and_then(Value::as_str);
    [code, field("message")].map(|text| text.unwrap_or_default().to_owned())
}

#[tokio::test]
async fn only_a_page_opens_a_shell_in_a_container_of_this_daemon() {
    let engine = Fake::new("docker", "1.44");
    let daemon = Daemon::searching(search(&engine), AuthState::localhost());
    let port = listen(&daemon).await;
    let mut of_another = open(DOCKER, &database());
    of_another["daemon"] = json!("another");
    for bad in [
        open("../x", &database()),
        open(DOCKER, "shop-db-1"),
        of_another,
    ] {
        let [code, _] = refused(page::console(port, bad.clone()).await).await;
        assert!(code == "containers-bad-target", "{bad}: {code}");
    }

    let policy = AuthPolicy::Bearer("peer-token".to_owned());
    let auth = AuthState::fixed(policy, SessionEpoch::in_memory_detached());
    let peer = Daemon::searching(search(&engine), auth);
    let port = listen(&peer).await;
    let socket = with_bearer(port, "peer-token").await;
    let fields = open(DOCKER, &database());
    let [code, _] = refused(Channel::open(socket, "console", fields).await).await;
    assert_eq!(code, "containers-operator-only");
    assert_eq!(engine.log(), "", "no engine is asked");
}
