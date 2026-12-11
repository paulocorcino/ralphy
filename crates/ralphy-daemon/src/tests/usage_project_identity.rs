//! `/api/usage` and `/api/spend` select an entry's rows by its project identity.

use super::*;

/// The Claude store, a ledger row and a registry entry with key `path-abc` and
/// project `o/r`; the entry's checkout holds one interactive session `int-sess`.
struct Fixture {
    ledger: tempfile::TempDir,
    claude: tempfile::TempDir,
    registry: tempfile::TempDir,
}

fn fixture() -> Fixture {
    let ledger = tempfile::tempdir().unwrap();
    std::fs::write(
        ledger.path().join("o-r.jsonl"),
        "{\"project\":\"o/r\",\"issue\":1,\"phase\":\"execute\",\"agent\":\"a\",\"model\":\
        \"unknown\",\"session_id\":\"run-sess\",\"outcome\":\"ok\",\"tokens\":{\"input\":700,\
        \"output\":0,\"cache_read\":0,\"cache_creation\":0},\"ts\":\"2026-06-15T12:00:00+00:\
        00\"}\n",
    )
    .unwrap();
    let checkout = tempfile::tempdir().unwrap();
    let claude = tempfile::tempdir().unwrap();
    let key: String = checkout
        .path()
        .to_string_lossy()
        .chars()
        .map(|c| if c.is_ascii_alphanumeric() { c } else { '-' })
        .collect();
    let ws = claude.path().join(key);
    std::fs::create_dir_all(&ws).unwrap();
    std::fs::write(
        ws.join("int-sess.jsonl"),
        "{\"requestId\":\"r1\",\"timestamp\":\"2026-07-10T10:00:00Z\",\"message\":{\"id\":\
        \"m1\",\"model\":\"claude-opus-4-8\",\"usage\":{\"input_tokens\":10,\
        \"output_tokens\":1,\"cache_read_input_tokens\":0,\"cache_creation_input_tokens\":0}}}",
    )
    .unwrap();
    let registry = tempfile::tempdir().unwrap();
    let mut store = registry::RegistryStore::default();
    store.upsert("path-abc", &checkout.path().to_string_lossy());
    store.repos.get_mut("path-abc").unwrap().project = Some("o/r".to_owned());
    registry::save_to(&store, &registry.path().join("repos.toml")).unwrap();
    // The checkout must outlive the fixture only as a path the scan compares.
    drop(checkout);
    Fixture {
        ledger,
        claude,
        registry,
    }
}

async fn get_json(f: &Fixture, uri: &str) -> serde_json::Value {
    let resp = router(
        None,
        f.registry.path().join("repos.toml"),
        f.ledger.path().to_path_buf(),
        StorePaths {
            claude_projects_dir: f.claude.path().to_path_buf(),
            ..Default::default()
        },
        Instant::now(),
        idle_shutdown(),
        auth::AuthState::localhost(),
    )
    .oneshot(Request::builder().uri(uri).body(Body::empty()).unwrap())
    .await
    .unwrap();
    assert_eq!(resp.status(), StatusCode::OK);
    serde_json::from_str(&body_text(resp).await).unwrap()
}

#[tokio::test]
async fn interactive_usage_is_attributed_to_the_project_identity() {
    let f = fixture();
    let body = get_json(&f, "/api/usage?project=o%2Fr").await;
    let interactive = body["interactive"].as_array().unwrap();
    let row = interactive.iter().find(|r| r["session_id"] == "int-sess");
    assert_eq!(
        row.map(|r| r["project"].clone()),
        Some("o/r".into()),
        "{body}"
    );
}

#[tokio::test]
async fn spend_joins_run_and_interactive_rows_by_project_identity() {
    let f = fixture();
    let body = get_json(&f, "/api/spend?project=o%2Fr").await;
    assert_eq!(body["tokens"]["total"], 711, "{body}");
}

#[tokio::test]
async fn a_peer_row_joins_the_same_project_identity() {
    let peer = usage::UsageContribution {
        daemon_id: None,
        records: vec![],
        interactive: vec![
            serde_json::json!({ "project": "o/r", "session_id": "peer-int" }),
            serde_json::json!({ "project": "path-abc", "session_id": "peer-other" }),
        ],
    };
    let local = usage::UsageContribution {
        daemon_id: Some("local".to_owned()),
        records: vec![],
        interactive: vec![],
    };
    let descriptor = peer::PeerDescriptor {
        daemon_id: "peer".to_owned(),
        name: "peer".to_owned(),
        avatar: String::new(),
        address: "127.0.0.1".to_owned(),
        port: 1,
        environment: "Linux".to_owned(),
        os: String::new(),
        token: "token".to_owned(),
        protocol_version: peer::PEER_PROTOCOL_VERSION,
        tunnel: None,
        nudge: None,
    };
    let mut fleet = usage::fold_fleet_usage(
        local,
        [(
            descriptor,
            Arc::new(peer::join::PeerAnswer::Answered {
                status: 200,
                body: serde_json::to_vec(&peer).unwrap(),
            }),
        )],
        [],
    );
    usage::scope_to_project(&mut fleet, "o/r");
    assert_eq!(fleet.interactive.len(), 1);
    assert_eq!(fleet.interactive[0]["session_id"], "peer-int");
}
