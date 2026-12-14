//! The `usage` verb serves the kept usage snapshots with the live scan.

use super::*;

/// One kept session, `kept-sess`, from 09:00 to 11:00, that no vendor store
/// holds any more.
fn kept_usage_dir() -> tempfile::TempDir {
    let usage_dir = tempfile::tempdir().expect("temp dir");
    let interactive = usage_dir.path().join("interactive");
    std::fs::create_dir_all(&interactive).expect("interactive dir");
    std::fs::write(
        interactive.join("owner_repo.jsonl"),
        "{\"session_id\":\"kept-sess\",\"agent\":\"claude\",\"model\":\"claude-opus-4-8\",\
        \"project\":\"owner/repo\",\"actor_email\":null,\"tokens\":{\"input\":10,\"output\":1,\
        \"cache_read\":0,\"cache_creation\":0},\"first_ts\":\"2026-07-10T09:00:00Z\",\
        \"last_ts\":\"2026-07-10T11:00:00Z\"}\n",
    )
    .expect("kept snapshot");
    usage_dir
}

async fn interactive_ids(usage_dir: &Path, uri: &str) -> Vec<String> {
    let empty_store = tempfile::tempdir().expect("temp dir");
    let resp = router(
        None,
        PathBuf::from("does-not-exist"),
        usage_dir.to_path_buf(),
        StorePaths {
            claude_projects_dir: empty_store.path().to_path_buf(),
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
    let raw = resp.into_body().collect().await.unwrap().to_bytes();
    let body: serde_json::Value = serde_json::from_slice(&raw).unwrap();
    assert!(body["records"].is_array(), "{body}");
    body["interactive"]
        .as_array()
        .expect("interactive array")
        .iter()
        .filter_map(|r| r["session_id"].as_str().map(str::to_owned))
        .collect()
}

#[tokio::test]
async fn the_usage_verb_serves_a_kept_session_until_since_passes_its_last_timestamp() {
    let usage_dir = kept_usage_dir();
    let inside = interactive_ids(usage_dir.path(), "/api/usage?since=2026-07-10T10:00:00Z").await;
    assert_eq!(
        inside,
        ["kept-sess"],
        "no vendor store holds it; last_ts is after since"
    );
    let at = interactive_ids(usage_dir.path(), "/api/usage?since=2026-07-10T11:00:00Z").await;
    assert_eq!(
        at,
        ["kept-sess"],
        "since equal to last_ts keeps the session"
    );
    let after = interactive_ids(usage_dir.path(), "/api/usage?since=2026-07-10T12:00:00Z").await;
    assert!(after.is_empty(), "{after:?}");
}
