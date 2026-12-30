//! A console that a page of one daemon opens on a peer: its record is on the desk
//! of the first daemon, and its conversation is kept by the peer (issue #1588).

use super::*;

const RECORD: &str = "w-peer";

async fn send_json(port: u16, line: &str, body: &serde_json::Value) -> u16 {
    let body = body.to_string();
    let request = format!(
        "{line} HTTP/1.1\r\nHost: 127.0.0.1:{port}\r\nContent-Type: application/json\r\n\
        Content-Length: {}\r\nConnection: close\r\n\r\n{body}",
        body.len()
    );
    exchange(port, &request).await.0
}

async fn change_desk(port: u16, seq: u64, change: serde_json::Value) {
    let body = serde_json::json!({ "seq": seq, "generation": 0, "changes": [change] });
    let status = send_json(port, "PUT /api/desk?tab=t1", &body).await;
    assert_eq!(status, 200, "the desk took the change");
}

/// The consoles of the custody record in `store`, as `(record, desk, ended)`.
fn custody(store: &Path) -> Vec<(String, String, bool)> {
    let file = store.join("consoles").join("custody.json");
    let Ok(text) = std::fs::read_to_string(file) else {
        return Vec::new();
    };
    // A reader can meet the file while it is replaced.
    let read: serde_json::Value = serde_json::from_str(&text).unwrap_or_default();
    let text = |v: &serde_json::Value| v.as_str().unwrap_or_default().to_owned();
    let field = |v: &serde_json::Value, key| v.get(key).cloned().unwrap_or_default();
    let consoles = field(&read, "consoles");
    let consoles = consoles.as_array().into_iter().flatten();
    consoles
        .map(|c| {
            let (record, desk) = (field(c, "record"), field(c, "desk"));
            (text(&record), text(&desk), field(c, "ended") == true)
        })
        .collect()
}

async fn until_custody(store: &Path, wanted: &[(String, String, bool)]) {
    let deadline = Instant::now() + Duration::from_secs(10);
    while custody(store) != wanted {
        let now = custody(store);
        assert!(Instant::now() < deadline, "{now:?} is not {wanted:?}");
        tokio::time::sleep(Duration::from_millis(25)).await;
    }
}

#[tokio::test]
async fn a_peer_keeps_a_console_until_the_desk_that_opened_it_closes_it() {
    let (peer_store, _peer_repo, _local_store, _local_repo, peer, local) = fixture().await;
    let window = serde_json::json!({
        "id": RECORD, "kind": "agent", "repo": peer_repo(), "agent": "claude",
        "rect": { "left": 0, "top": 0, "width": 700, "height": 400 },
    });
    let create = serde_json::json!({ "op": "create", "type": "window", "record": window });
    change_desk(local.port, 1, create).await;

    let fields = serde_json::json!({ "repo": peer_repo(), "agent": "claude", "record": RECORD });
    let mut ws = Ws::new(page::console(local.port, fields).await);
    read_until(&mut ws, "READY", true).await;
    ws.send(terminal(b"quit\r")).await.unwrap();
    let kept = [(RECORD.to_owned(), LOCAL_ID.to_owned(), true)];
    until_custody(peer_store.path(), &kept).await;

    // A page cannot say what the desk of a daemon has.
    let none = serde_json::json!({ "daemon_id": LOCAL_ID, "records": [] });
    let from_page = send_json(peer.port, "POST /api/peer/desk-records", &none).await;
    let on_local = send_json(local.port, "POST /api/peer/desk-records", &none).await;
    assert_eq!((from_page, on_local), (401, 403));
    assert_eq!(custody(peer_store.path()), kept);

    let remove = serde_json::json!({ "op": "remove", "type": "window", "id": RECORD });
    change_desk(local.port, 2, remove).await;
    until_custody(peer_store.path(), &[]).await;
}

/// Open the console `RECORD` on the peer from the page of `local`, with its
/// record on the desk of `local`.
async fn open_on_peer(local: u16) -> Ws {
    let window = serde_json::json!({
        "id": RECORD, "kind": "agent", "repo": peer_repo(), "agent": "claude",
        "rect": { "left": 0, "top": 0, "width": 700, "height": 400 },
    });
    let create = serde_json::json!({ "op": "create", "type": "window", "record": window });
    change_desk(local, 1, create).await;
    let fields = serde_json::json!({ "repo": peer_repo(), "agent": "claude", "record": RECORD });
    let mut ws = Ws::new(page::console(local, fields).await);
    read_until(&mut ws, "READY", true).await;
    ws
}

/// Wait until the peer keeps the console as Always on.
async fn until_told_always_on(store: &Path) {
    let file = store.join("consoles").join("custody.json");
    let deadline = Instant::now() + Duration::from_secs(10);
    while !std::fs::read_to_string(&file).is_ok_and(|t| t.contains("\"always_on_by\"")) {
        assert!(Instant::now() < deadline, "the peer never heard of it");
        tokio::time::sleep(Duration::from_millis(25)).await;
    }
}

/// Another daemon with the store of the peer, as after a restart.
async fn start_peer_again(store: &Path) -> Daemon {
    let auth = AuthState::fixed(
        AuthPolicy::Bearer("peer-token".to_owned()),
        SessionEpoch::in_memory_detached(),
    );
    serve(identity(PEER_ID, "peer"), store.join("repos.toml"), auth).await
}

/// End a daemon, and with it all it tells and serves.
fn stop(daemon: &Daemon) {
    daemon.shutdown.send_replace(true);
    daemon.task.abort();
}

/// Change the one kept console of `store`, while no daemon runs there.
fn change_kept(store: &Path, change: impl Fn(&mut serde_json::Value)) {
    let file = store.join("consoles").join("custody.json");
    let text = std::fs::read_to_string(&file).expect("the record");
    let mut kept: serde_json::Value = serde_json::from_str(&text).expect("it parses");
    change(kept.pointer_mut("/consoles/0").expect("one console"));
    std::fs::write(&file, kept.to_string()).expect("the record is written");
}

/// The one kept console of `store`.
fn kept_console(store: &Path) -> serde_json::Value {
    let file = store.join("consoles").join("custody.json");
    let text = std::fs::read_to_string(file).expect("the record");
    let kept: serde_json::Value = serde_json::from_str(&text).expect("it parses");
    kept.pointer("/consoles/0").cloned().expect("one console")
}

/// The console was active and is not Always on. The other daemon is off.
#[tokio::test]
async fn a_peer_continues_an_active_console_in_its_conversation_alone() {
    let (peer_store, _peer_repo, _local_store, _local_repo, peer, local) = fixture().await;
    let mut ws = open_on_peer(local.port).await;
    ws.send(terminal(b"quit\r")).await.unwrap();
    let state = |ended| [(RECORD.to_owned(), LOCAL_ID.to_owned(), ended)];
    until_custody(peer_store.path(), &state(true)).await;
    stop(&peer);
    stop(&local);
    // As a stop leaves an active console whose agent had a turn.
    change_kept(peer_store.path(), |console| {
        console["ended"] = false.into();
        console["root"] = serde_json::Value::Null;
        console["conversation"]["can_continue"] = true.into();
    });
    let before = kept_console(peer_store.path());

    let again = start_peer_again(peer_store.path()).await;
    let started = |c: &serde_json::Value| c["ended"] == false && c["session"] != before["session"];
    let deadline = Instant::now() + Duration::from_secs(10);
    while !started(&kept_console(peer_store.path())) {
        assert!(Instant::now() < deadline, "the peer did not start it");
        tokio::time::sleep(Duration::from_millis(25)).await;
    }
    let after = kept_console(peer_store.path());
    assert!(before["conversation"]["id"].is_string(), "{before}");
    assert_eq!(after["conversation"]["id"], before["conversation"]["id"]);
    stop(&again);
}

/// Each start of the daemon that has the desk sends its whole list.
#[tokio::test]
async fn a_restart_of_the_daemon_with_the_desk_leaves_the_console_running() {
    let (peer_store, _peer_repo, local_store, _local_repo, peer, local) = fixture().await;
    let _ws = open_on_peer(local.port).await;
    let before = kept_console(peer_store.path());
    stop(&local);
    let registry = local_store.path().join("repos.toml");
    let back = serve(
        identity(LOCAL_ID, "local"),
        registry,
        AuthState::localhost(),
    )
    .await;
    let on = serde_json::json!({
        "op": "set", "type": "window", "id": RECORD, "fields": { "alwaysOn": true },
    });
    change_desk(back.port, 2, on).await;
    until_told_always_on(peer_store.path()).await;
    let after = kept_console(peer_store.path());
    assert_eq!(after["session"], before["session"]);
    let (_, sessions) = http_request(peer.port, "GET", "/api/sessions", Some("peer-token")).await;
    assert!(sessions.contains(RECORD), "it runs on: {sessions}");
    stop(&back);
    stop(&peer);
}

/// The desk hears nothing here: the peer starts from what it keeps. Then the
/// other daemon comes back, with a desk where the console was closed.
#[tokio::test]
async fn a_peer_starts_an_always_on_console_alone_and_ends_it_when_it_was_closed() {
    let (peer_store, _peer_repo, local_store, _local_repo, peer, local) = fixture().await;
    let mut ws = open_on_peer(local.port).await;
    let on = serde_json::json!({
        "op": "set", "type": "window", "id": RECORD, "fields": { "alwaysOn": true },
    });
    change_desk(local.port, 2, on).await;
    until_told_always_on(peer_store.path()).await;
    ws.send(terminal(b"quit\r")).await.unwrap();
    let state = |ended| [(RECORD.to_owned(), LOCAL_ID.to_owned(), ended)];
    until_custody(peer_store.path(), &state(true)).await;
    stop(&peer);
    stop(&local);

    let again = start_peer_again(peer_store.path()).await;
    until_custody(peer_store.path(), &state(false)).await;

    let desk = local_store.path().join("desk.toml");
    std::fs::remove_file(&desk).expect("the desk was saved");
    peer::write_descriptor(local_store.path(), &descriptor(PEER_ID, again.port))
        .expect("the peer descriptor is written");
    let registry = local_store.path().join("repos.toml");
    let back = serve(
        identity(LOCAL_ID, "local"),
        registry,
        AuthState::localhost(),
    )
    .await;
    until_custody(peer_store.path(), &[]).await;
    let (_, sessions) = http_request(again.port, "GET", "/api/sessions", Some("peer-token")).await;
    assert!(!sessions.contains(RECORD), "it ended: {sessions}");
    stop(&back);
    stop(&again);
}
