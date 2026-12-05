use super::*;

/// An `OpenCode` console loads Ralphy's state plugin (ADR-0085 D2): the live
/// child's `OPENCODE_CONFIG_CONTENT` names the session's plugin file, and
/// only it, as a `file:///` URL; `RALPHY_STATUS_FILE` names the session's
/// status file; the plugin file holds the plugin; a line in the status file
/// shows up on `/api/sessions`; both files go with the session.
#[tokio::test]
async fn an_opencode_console_is_launched_with_the_state_plugin() {
    let dir = tempfile::tempdir().unwrap();
    std::env::set_var("SESSION_TEST_CHILD_VERSION", "1.19.0");
    let (port, store) = start_daemon(dir.path()).await;
    let mut ws = page::console(
        port,
        serde_json::json!({ "repo": "owner/statelab", "agent": "opencode" }),
    )
    .await;
    let sessions_dir = store.join("sessions");
    let status = sessions_dir.join("1.agent-status.jsonl");
    let plugin = sessions_dir.join("1.state-plugin.js");

    let ask = b"env RALPHY_STATUS_FILE\renv OPENCODE_CONFIG_CONTENT\r";
    ws.send(terminal(ask)).await.unwrap();
    let want_env = flatten(&format!(
        "ENV:RALPHY_STATUS_FILE={}",
        status.to_string_lossy()
    ));
    let entry = flatten(&plugin.to_string_lossy());
    let want_config = format!(
        r#"ENV:OPENCODE_CONFIG_CONTENT={{"plugin":["file:///{}"]}}"#,
        entry.trim_start_matches('/')
    );
    let got = tokio::time::timeout(Duration::from_secs(10), async {
        let mut acc = String::new();
        while let Some(msg) = ws.next().await {
            let bytes = match msg.unwrap() {
                Message::Binary(b) => b,
                Message::Text(_)
                | Message::Ping(_)
                | Message::Pong(_)
                | Message::Close(_)
                | Message::Frame(_) => continue,
            };
            if let Ok(Frame::Terminal { data, .. }) = protocol::decode(&bytes) {
                if data
                    .windows(CURSOR_POSITION_REQUEST.len())
                    .any(|w| w == CURSOR_POSITION_REQUEST)
                {
                    ws.send(terminal(CURSOR_POSITION_REPLY)).await.unwrap();
                }
                acc.push_str(&String::from_utf8_lossy(&data));
                let flat = flatten(&acc);
                if flat.contains(&want_env) && flat.contains("ENV:OPENCODE_CONFIG_CONTENT=") {
                    return acc;
                }
            }
        }
        acc
    })
    .await
    .expect("the env round-trip must complete within 10s");
    let flat = flatten(&got);
    assert!(flat.contains(&want_env), "wanted {want_env}, got:\n{got}");
    assert!(
        flat.contains(&want_config),
        "wanted {want_config}, got:\n{got}"
    );
    let source = std::fs::read_to_string(&plugin).expect("the plugin file is written");
    assert!(source.contains("plugin.loaded"), "{source}");
    assert!(
        status.is_file(),
        "the status file exists before the plugin runs"
    );
    assert!(
        !sessions_dir.join("1.settings.json").exists(),
        "OpenCode takes a plugin: no settings file"
    );

    // "The plugin" writes its first line and a permission; the tick folds them.
    {
        use std::io::Write;
        let mut f = std::fs::OpenOptions::new()
            .append(true)
            .open(&status)
            .unwrap();
        writeln!(
            f,
            r#"{{"event":"plugin.loaded","ts":"2026-10-28T13:00:00.000Z"}}"#
        )
        .unwrap();
        writeln!(
            f,
            concat!(
                r#"{{"event":"permission.asked","session_id":"ses_1","tool_name":"bash","#,
                r#""tool_use_id":"per_1","ts":"2026-10-28T13:00:01.000Z"}}"#
            )
        )
        .unwrap();
    }
    let block = wait_for_block(port, |b| b.get("state").is_some()).await;
    assert_eq!(block["state"], "waiting", "{block}");
    assert_eq!(block["detail"], "permission: bash", "{block}");

    ws.send(terminal(b"quit\r")).await.unwrap();
    let deadline = Instant::now() + Duration::from_secs(10);
    while http_get(port, "/api/sessions").await != "[]" {
        assert!(Instant::now() < deadline, "the session did not end");
        tokio::time::sleep(Duration::from_millis(100)).await;
    }
    assert!(!status.exists(), "status file removed with the session");
    assert!(!plugin.exists(), "plugin file removed with the session");
}

/// A 2.x console runs `--standalone`, so its own server loads the v2 plugin
/// folder; the lines the plugin writes for a recorded TUI turn with a
/// permission (opencode 2.3.2) fold to working, waiting, then done.
#[tokio::test]
async fn a_2x_console_runs_standalone_and_shows_a_tui_turn() {
    let dir = tempfile::tempdir().expect("a temp dir");
    std::env::set_var("SESSION_TEST_CHILD_VERSION", "2.3.2");
    let (port, store) = start_daemon(dir.path()).await;
    let mut ws = page::console(
        port,
        serde_json::json!({ "repo": "owner/statelab", "agent": "opencode" }),
    )
    .await;
    let sessions_dir = store.join("sessions");
    let status = sessions_dir.join("1.agent-status.jsonl");
    ws.send(terminal(b"argv\r"))
        .await
        .expect("send the argv request");
    let echo = read_echo(&mut ws, |flat| flat.contains("ARGV:")).await;
    assert!(
        flatten(&echo).contains("ARGV:--standalone"),
        "the flag comes first, got:\n{echo}"
    );
    assert!(sessions_dir
        .join("1.state-plugin-v2")
        .join("index.js")
        .is_file());

    let at = |s: u8| format!(r#""ts":"2026-12-05T12:00:{s:02}.000Z"}}"#);
    append_status(&status, &format!(r#"{{"event":"plugin.loaded",{}"#, at(0)));
    append_status(
        &status,
        &format!(
            r#"{{"event":"session.status","session_id":"ses_1",{}"#,
            at(1)
        ),
    );
    let block = wait_for_block(port, |b| b["state"] == "working").await;
    assert_eq!(block["state"], "working", "{block}");
    append_status(
        &status,
        &format!(
            concat!(
                r#"{{"event":"permission.asked","session_id":"ses_1","tool_name":"shell","#,
                r#""tool_use_id":"per_1",{}"#
            ),
            at(2)
        ),
    );
    let block = wait_for_block(port, |b| b["state"] == "waiting").await;
    assert_eq!(block["detail"], "permission: shell", "{block}");
    append_status(
        &status,
        &format!(
            r#"{{"event":"permission.replied","session_id":"ses_1","tool_use_id":"per_1",{}"#,
            at(3)
        ),
    );
    append_status(
        &status,
        &format!(r#"{{"event":"session.idle","session_id":"ses_1",{}"#, at(4)),
    );
    wait_for_block(port, |b| b["state"] == "done").await;

    ws.send(terminal(b"quit\r")).await.expect("send quit");
    wait_for_no_session(port).await;
}
