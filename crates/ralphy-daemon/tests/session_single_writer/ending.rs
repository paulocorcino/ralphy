use super::*;

/// Launch a console and wait until its child answers a line.
async fn launch(port: u16) -> (Ws, u64) {
    let mut ws = page::console(
        port,
        json!({ "repo": "owner/workbench", "agent": "claude" }),
    )
    .await;
    ws.send(terminal(b"first\r"))
        .await
        .expect("the line is sent");
    read_until(&mut ws, "GOT:first", true).await;
    let (_, body) = http_request(port, "GET", "/api/sessions").await;
    let list: serde_json::Value = serde_json::from_str(&body).expect("the list is JSON");
    let id = list
        .get(0)
        .and_then(|session| session.get("id"))
        .and_then(serde_json::Value::as_u64)
        .expect("the console is listed");
    (ws, id)
}

/// The reason, exit code and cause of the end frame `ws` gets.
async fn end_of(ws: &mut Ws) -> serde_json::Value {
    let (ended, end) = drain_capturing_end(ws, 30).await;
    assert!(ended, "the console ends within 30 s");
    let end = end.expect("the end is announced");
    json!([end.get("reason"), end.get("exit_code"), end.get("cause")])
}

#[tokio::test]
async fn a_console_whose_child_exits_with_3_ends_with_code_3_and_cause_exited() {
    let dir = tempfile::tempdir().expect("a temp dir");
    let (port, _shutdown) = start_daemon(dir.path()).await;
    let (mut ws, _id) = launch(port).await;
    ws.send(terminal(b"exit 3\r"))
        .await
        .expect("the line is sent");
    assert_eq!(end_of(&mut ws).await, json!(["child-exited", 3, "exited"]));
}

#[tokio::test]
async fn a_closed_console_ends_with_cause_closed() {
    let dir = tempfile::tempdir().expect("a temp dir");
    let (port, _shutdown) = start_daemon(dir.path()).await;
    let (mut ws, id) = launch(port).await;
    let (status, _) = http_request(port, "POST", &format!("/api/sessions/close?id={id}")).await;
    assert_eq!(status, 200, "the console was live");
    assert_eq!(
        end_of(&mut ws).await,
        json!(["child-exited", null, "closed"])
    );
}
