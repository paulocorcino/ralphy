//! Free-console hosting exception coverage for local-fleet issue #352.

use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::time::{Duration, Instant};

use ralphy_daemon::auth::{AuthPolicy, AuthState};
use ralphy_daemon::epoch::SessionEpoch;
use ralphy_daemon::identity::Identity;
use ralphy_daemon::peer::{self, NudgeSpec, PeerDescriptor, PEER_PROTOCOL_VERSION};
use ralphy_daemon::protocol::{self, Frame};
use ralphy_daemon::{registry, router};
use ralphy_pty::{CURSOR_POSITION_REPLY, CURSOR_POSITION_REQUEST};
use tokio::io::{AsyncReadExt, AsyncWriteExt};
use tokio_tungstenite::tungstenite::Message;

use crate::page::{self, Channel as Ws};

const LOCAL_ID: &str = "01ARZ3NDEKTSV4RRFFQ69G5FAY";
const PEER_ID: &str = "01ARZ3NDEKTSV4RRFFQ69G5FAZ";
const SLUG: &str = "owner/shared";
const PEER_ENVIRONMENT: &str = "WSL: Ubuntu-22.04";

struct Daemon {
    port: u16,
    task: tokio::task::JoinHandle<()>,
    _shutdown: tokio::sync::watch::Sender<bool>,
}

fn identity(id: &str, name: &str) -> Identity {
    Identity {
        id: id.parse().expect("the test id parses"),
        name: name.to_owned(),
        avatar: "🐙".to_owned(),
    }
}

fn descriptor(port: u16) -> PeerDescriptor {
    PeerDescriptor {
        daemon_id: PEER_ID.to_owned(),
        name: "peer".to_owned(),
        avatar: "🐙".to_owned(),
        address: "127.0.0.1".to_owned(),
        port,
        environment: PEER_ENVIRONMENT.to_owned(),
        os: String::new(),
        token: "peer-token".to_owned(),
        protocol_version: PEER_PROTOCOL_VERSION,
        tunnel: None,
        nudge: Some(NudgeSpec {
            distro: "Ubuntu-22.04".to_owned(),
            unit: "ralphy-daemon.service".to_owned(),
        }),
    }
}

fn save_registry(path: &Path, repo: &Path) {
    let mut store = registry::RegistryStore::default();
    store.upsert(SLUG, &repo.to_string_lossy());
    registry::save_to(&store, path).expect("the registry is saved");
}

async fn serve(identity: Identity, registry_path: PathBuf, auth: Arc<AuthState>) -> Daemon {
    let listener = tokio::net::TcpListener::bind("127.0.0.1:0")
        .await
        .expect("the test port binds");
    let port = listener
        .local_addr()
        .expect("the test port has an address")
        .port();
    let (shutdown, rx) = tokio::sync::watch::channel(false);
    let app = router(
        Some(identity),
        registry_path,
        PathBuf::from("does-not-exist"),
        ralphy_daemon::StorePaths::default(),
        Instant::now(),
        rx,
        auth,
    );
    let task = tokio::spawn(async move {
        axum::serve(listener, app)
            .await
            .expect("the test server runs");
    });
    Daemon {
        port,
        task,
        _shutdown: shutdown,
    }
}

fn peer_repo() -> String {
    format!("{PEER_ID}/{SLUG}")
}

async fn launch(port: u16, fields: serde_json::Value) -> Ws {
    page::console(port, fields).await
}

type Seen = (String, Option<serde_json::Value>);
/// `want_open`: wait for `session-open` too; under load it can follow the text (#950).
async fn read_until(ws: &mut Ws, needle: &str, want_open: bool) -> Seen {
    let mut terminal = String::new();
    let mut open = None;
    let mut found = false;
    let completed = tokio::time::timeout(Duration::from_secs(10), async {
        while let Some(message) = ws.next().await {
            match message.expect("the websocket frame arrives") {
                Message::Binary(bytes) => match protocol::decode(&bytes) {
                    Ok(Frame::Terminal { data, .. }) => {
                        if data
                            .windows(CURSOR_POSITION_REQUEST.len())
                            .any(|window| window == CURSOR_POSITION_REQUEST)
                        {
                            ws.send(Message::Binary(
                                protocol::encode(&Frame::Terminal {
                                    session: 0,
                                    data: CURSOR_POSITION_REPLY.to_vec(),
                                })
                                .into(),
                            ))
                            .await
                            .expect("the frame is sent");
                        }
                        terminal.push_str(&String::from_utf8_lossy(&data));
                        found = terminal.replace("\r\n", "").contains(needle);
                        if found && (!want_open || open.is_some()) {
                            return true;
                        }
                    }
                    Ok(Frame::Command(command)) if command.verb == "session-open" => {
                        open = Some(command.payload);
                        if found {
                            return true;
                        }
                    }
                    Ok(Frame::Command(command))
                        if command.verb == "session-end" && needle == "session-end" =>
                    {
                        return true;
                    }
                    _ => {}
                },
                Message::Close(_) => return true,
                Message::Text(_) | Message::Ping(_) | Message::Pong(_) | Message::Frame(_) => {}
            }
        }
        true
    })
    .await;
    assert!(
        completed.is_ok(),
        "timed out waiting for {needle:?}; open={open:?}; terminal={terminal:?}"
    );
    (terminal, open)
}

async fn send_line(ws: &mut Ws, line: &str) {
    ws.send(Message::Binary(
        protocol::encode(&Frame::Terminal {
            session: 0,
            data: format!("{line}\r").into_bytes(),
        })
        .into(),
    ))
    .await
    .expect("the frame is sent");
}

async fn http_json(port: u16, method: &str, path: &str, bearer: Option<&str>) -> serde_json::Value {
    let mut stream = tokio::net::TcpStream::connect(("127.0.0.1", port))
        .await
        .expect("the test socket connects");
    let auth = bearer.map_or_default(|token| format!("Authorization: Bearer {token}\r\n"));
    let request = format!(
        "{method} {path} HTTP/1.1\r\nHost: 127.0.0.1:{port}\r\n{auth}\
        Content-Length: 0\r\nConnection: close\r\n\r\n"
    );
    stream
        .write_all(request.as_bytes())
        .await
        .expect("the request is written");
    let mut response = Vec::new();
    stream
        .read_to_end(&mut response)
        .await
        .expect("the reply is read");
    let text = String::from_utf8(response).expect("the reply is UTF-8");
    assert!(text.starts_with("HTTP/1.1 200"), "{text}");
    serde_json::from_str(text.split_once("\r\n\r\n").expect("the reply has a body").1)
        .expect("the body is JSON")
}

#[tokio::test]
async fn peer_free_console_is_local_and_agent_stays_on_the_owner() {
    super::prepare_environment();
    let peer_store = tempfile::tempdir().unwrap();
    let peer_repo_dir = tempfile::tempdir().unwrap();
    let peer_registry = peer_store.path().join("repos.toml");
    save_registry(&peer_registry, peer_repo_dir.path());
    // The console name is a per-repo opt-in read from the OWNING daemon's copy
    // of the repo, so the repo the peer hosts is the one that has to carry it.
    std::fs::create_dir_all(peer_repo_dir.path().join(".ralphy")).unwrap();
    std::fs::write(
        peer_repo_dir.path().join(".ralphy").join("settings.json"),
        r#"{"claude":{"console_name":true}}"#,
    )
    .unwrap();
    let peer = serve(
        identity(PEER_ID, "peer"),
        peer_registry,
        AuthState::fixed(
            AuthPolicy::Bearer("peer-token".to_owned()),
            SessionEpoch::in_memory_detached(),
        ),
    )
    .await;

    let local_store = tempfile::tempdir().unwrap();
    let local_repo_dir = tempfile::tempdir().unwrap();
    let local_registry = local_store.path().join("repos.toml");
    save_registry(&local_registry, local_repo_dir.path());
    peer::write_descriptor(local_store.path(), &descriptor(peer.port)).unwrap();
    let local = serve(
        identity(LOCAL_ID, "local"),
        local_registry,
        AuthState::localhost(),
    )
    .await;

    let repo = peer_repo();
    a_free_console_runs_on_this_daemon(&local, &peer, &repo, &peer_repo_dir).await;
    an_agent_console_runs_on_the_owner(&local, &peer, &repo).await;
    the_owner_folds_the_console_name(&local, &repo).await;

    local.task.abort();
    peer.task.abort();
}

/// A free console on a peer repo runs here, keeps its launcher argv, and reattaches here.
async fn a_free_console_runs_on_this_daemon(
    local: &Daemon,
    peer: &Daemon,
    repo: &str,
    peer_repo_dir: &tempfile::TempDir,
) {
    let mut console = launch(
        local.port,
        serde_json::json!({ "console": 1, "repo": repo }),
    )
    .await;
    let (_, open) = read_until(&mut console, "READY", true).await;
    let open = open.expect("free console must announce its effective environment");
    let console_id = open
        .get("session")
        .and_then(serde_json::Value::as_u64)
        .expect("the reply has a number");
    assert_eq!(open["daemon_id"], LOCAL_ID);
    assert_eq!(open["environment"], PEER_ENVIRONMENT);
    send_line(&mut console, "argv").await;
    let (argv, _) = read_until(&mut console, "ARGV:", false).await;
    assert!(
        argv.replace("\r\n", "").contains(&format!(
            "ARGV:-d Ubuntu-22.04 --cd {}",
            peer_repo_dir.path().display()
        )),
        "launcher argv did not preserve typed WSL tokens: {argv}"
    );

    let local_rows = http_json(local.port, "GET", "/api/sessions?local=1", None).await;
    assert_eq!(local_rows.as_array().expect("a list of rows").len(), 1);
    assert_eq!(local_rows[0]["repo"], peer_repo());
    assert_eq!(local_rows[0]["kind"], "console");
    assert_eq!(local_rows[0]["daemon_id"], LOCAL_ID);
    assert_eq!(local_rows[0]["environment"], PEER_ENVIRONMENT);
    let peer_rows = http_json(
        peer.port,
        "GET",
        "/api/sessions?local=1",
        Some("peer-token"),
    )
    .await;
    assert!(
        peer_rows.as_array().expect("a list of rows").is_empty(),
        "peer daemon unexpectedly hosted the free console: {peer_rows}"
    );

    console.close(None).await.expect("close the console");
    drop(console);
    let mut console = launch(
        local.port,
        serde_json::json!({ "id": console_id, "repo": repo, "daemon": LOCAL_ID, "takeover": 1 }),
    )
    .await;
    let (replayed, reopened) = read_until(&mut console, "ARGV:", true).await;
    assert!(replayed.contains("-d Ubuntu-22.04 --cd"));
    assert_eq!(
        reopened
            .expect("the reattached console announces itself")
            .get("daemon_id")
            .and_then(serde_json::Value::as_str),
        Some(LOCAL_ID)
    );
    let close = http_json(
        local.port,
        "POST",
        &format!(
            "/api/sessions/close?id={console_id}&daemon={LOCAL_ID}&repo={}",
            repo.replace('/', "%2F")
        ),
        None,
    )
    .await;
    assert_eq!(close["closed"], true);
    drop(console);
}

/// An agent console on a peer repo runs on the peer, named there.
async fn an_agent_console_runs_on_the_owner(local: &Daemon, peer: &Daemon, repo: &str) {
    let mut agent = launch(
        local.port,
        serde_json::json!({ "repo": repo, "agent": "claude" }),
    )
    .await;
    let (_, agent_open) = read_until(&mut agent, "READY", true).await;
    let agent_open = agent_open.expect("peer agent must announce its owning daemon");
    assert_eq!(agent_open["daemon_id"], PEER_ID);
    assert_eq!(agent_open["environment"], PEER_ENVIRONMENT);
    send_line(&mut agent, "argv").await;
    let (agent_argv, _) = read_until(&mut agent, "ARGV:", false).await;
    let argv = agent_argv.replace("\r\n", "");
    let argv = argv.split("ARGV:").nth(1).unwrap_or_default();
    // Every Claude launch starts with its conversation id; the name follows.
    let named = argv
        .strip_prefix("--session-id ")
        .and_then(|r| r.split_once(' '));
    let named = named.map_or("", |(_, rest)| rest);
    assert!(
        !argv.contains("-d ") && !argv.contains("--cd"),
        "agent session received free-console launcher tokens: {agent_argv}"
    );
    // A peer-hosted Claude console is named like a local one — the naming lives
    // in `spec_for`, which the OWNING daemon runs, so proxying must not lose it.
    // That is also what pins WHERE the opt-in is read: the peer's own copy of the
    // repo, written above. Were the gate read on the requesting daemon instead,
    // this repo would look un-opted and the name would vanish.
    assert!(
        named.starts_with("--name wb-"),
        "a peer-hosted Claude console must still be named: {agent_argv}"
    );
    // No `name` on the launch is exactly what an older peer sees (it drops the
    // unknown key): the owner keeps the hex name.
    let hex = named.split(' ').nth(1).unwrap_or_default();
    let tail = hex.strip_prefix("wb-shared-").unwrap_or_default();
    assert!(
        tail.len() == 4
            && tail
                .chars()
                .all(|c| c.is_ascii_digit() || ('a'..='f').contains(&c)),
        "a name-less launch keeps wb-<repo>-<4 hex>: {agent_argv}"
    );

    let local_rows = http_json(local.port, "GET", "/api/sessions?local=1", None).await;
    assert!(
        local_rows.as_array().expect("a list of rows").is_empty(),
        "agent session leaked into local manager: {local_rows}"
    );
    let peer_rows = http_json(
        peer.port,
        "GET",
        "/api/sessions?local=1",
        Some("peer-token"),
    )
    .await;
    assert_eq!(peer_rows.as_array().expect("a list of rows").len(), 1);
    assert_eq!(peer_rows[0]["kind"], "agent");
    assert_eq!(peer_rows[0]["daemon_id"], PEER_ID);
}

/// The owning daemon folds a console name before it reaches argv.
async fn the_owner_folds_the_console_name(local: &Daemon, repo: &str) {
    // The relay forwards the console name and the OWNING daemon folds it: the
    // raw name, with the characters `cmd.exe` would read again, never reaches
    // argv.
    let mut named = launch(
        local.port,
        serde_json::json!({
            "repo": repo,
            "agent": "claude",
            "name": "a&b %PATH% \"x\"",
        }),
    )
    .await;
    let (_, named_open) = read_until(&mut named, "READY", true).await;
    let named_open = named_open.expect("peer agent must announce its name");
    assert_eq!(named_open["name"], "wb-a-b-path-x");
    send_line(&mut named, "argv").await;
    // The echo of a second line proves the whole ARGV line has arrived.
    send_line(&mut named, "end").await;
    let (named_argv, _) = read_until(&mut named, "GOT:end", false).await;
    let argv = named_argv
        .replace("\r\n", "")
        .split("ARGV:")
        .nth(1)
        .and_then(|rest| rest.split("GOT:").next())
        .unwrap_or_default()
        .to_owned();
    assert_eq!(
        argv.split(' ').nth(3), // after `--session-id <id> --name`
        Some("wb-a-b-path-x"),
        "the folded console name is the --name: {named_argv}"
    );
    assert!(
        !argv.contains(['&', '%', '"']),
        "a raw console name reached argv: {named_argv}"
    );
}

/// A peer that advertises no WSL distro is on another machine (ADR-0067 §7):
/// its free console runs on the peer, so it outlives this computer, and a
/// reattach through the relay reaches the same session.
#[tokio::test]
async fn a_free_console_on_a_peer_with_no_distro_runs_on_the_peer() {
    super::prepare_environment();
    let peer_store = tempfile::tempdir().unwrap();
    let peer_repo_dir = tempfile::tempdir().unwrap();
    let peer_registry = peer_store.path().join("repos.toml");
    save_registry(&peer_registry, peer_repo_dir.path());
    let peer = serve(
        identity(PEER_ID, "peer"),
        peer_registry,
        AuthState::fixed(
            AuthPolicy::Bearer("peer-token".to_owned()),
            SessionEpoch::in_memory_detached(),
        ),
    )
    .await;

    let local_store = tempfile::tempdir().unwrap();
    let local_repo_dir = tempfile::tempdir().unwrap();
    let local_registry = local_store.path().join("repos.toml");
    save_registry(&local_registry, local_repo_dir.path());
    let no_distro = PeerDescriptor {
        nudge: None,
        tunnel: None,
        ..descriptor(peer.port)
    };
    peer::write_descriptor(local_store.path(), &no_distro).unwrap();
    let local = serve(
        identity(LOCAL_ID, "local"),
        local_registry,
        AuthState::localhost(),
    )
    .await;

    let repo = peer_repo();
    let mut console = launch(
        local.port,
        serde_json::json!({ "console": 1, "repo": repo }),
    )
    .await;
    let (_, open) = read_until(&mut console, "READY", true).await;
    let open = open.expect("the peer's console must announce its owner");
    let console_id = open["session"].as_u64().unwrap();
    assert_eq!(open["daemon_id"], PEER_ID);
    assert_eq!(open["environment"], PEER_ENVIRONMENT);
    send_line(&mut console, "tunnel-marker").await;
    read_until(&mut console, "GOT:tunnel-marker", false).await;

    let peer_rows = http_json(
        peer.port,
        "GET",
        "/api/sessions?local=1",
        Some("peer-token"),
    )
    .await;
    assert_eq!(peer_rows.as_array().unwrap().len(), 1, "got: {peer_rows}");
    assert_eq!(peer_rows[0]["kind"], "console");
    let local_rows = http_json(local.port, "GET", "/api/sessions?local=1", None).await;
    assert!(
        local_rows.as_array().unwrap().is_empty(),
        "the console must not run here: {local_rows}"
    );

    console.close(None).await.unwrap();
    drop(console);
    let mut console = launch(
        local.port,
        serde_json::json!({ "id": console_id, "repo": repo, "takeover": 1 }),
    )
    .await;
    let (replayed, reopened) = read_until(&mut console, "GOT:tunnel-marker", true).await;
    assert!(replayed.contains("GOT:tunnel-marker"), "got: {replayed}");
    assert_eq!(reopened.unwrap()["daemon_id"], PEER_ID);

    local.task.abort();
    peer.task.abort();
}
