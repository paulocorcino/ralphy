//! A window removed from the desk takes its inactive console with it
//! (ADR-0083 D6).

use super::*;

async fn put_with(app: &Router, changes: serde_json::Value) {
    let body = serde_json::json!({ "seq": 1, "changes": changes });
    let res = app
        .clone()
        .oneshot(
            Request::builder()
                .method("PUT")
                .uri("/api/desk")
                .header("content-type", "application/json")
                .body(Body::from(body.to_string()))
                .unwrap(),
        )
        .await
        .unwrap();
    assert_eq!(res.status(), StatusCode::OK);
}

fn kept_records(dir: &Path) -> Vec<serde_json::Value> {
    let text = std::fs::read_to_string(dir.join("consoles").join("custody.json")).unwrap();
    let record: serde_json::Value = serde_json::from_str(&text).unwrap();
    let consoles = record["consoles"].as_array().cloned().unwrap_or_default();
    consoles.iter().map(|c| c["record"].clone()).collect()
}

#[tokio::test]
async fn removing_a_window_forgets_its_inactive_console() {
    let dir = tempfile::tempdir().unwrap();
    let window = window_json("w-a", &serde_json::Value::Null, false);
    desk_put(dir.path(), serde_json::json!([create("window", &window)])).await;
    let inactive = serde_json::json!({ "version": 1, "consoles": [{
        "record": "w-a", "session": 1, "repo": "owner/repo", "agent": "claude",
        "kind": "console", "checkout": null, "environment": null, "root": null,
        "screen": false, "ended": true,
        "conversation": { "id": "c1", "can_continue": true },
    }]});
    std::fs::create_dir_all(dir.path().join("consoles")).unwrap();
    let custody = dir.path().join("consoles").join("custody.json");
    std::fs::write(&custody, inactive.to_string()).unwrap();
    let app = desk_router(dir.path());

    let moved = serde_json::json!({ "rect": rect_at(50.0) });
    put_with(&app, serde_json::json!([set("window", "w-a", &moved)])).await;
    assert_eq!(kept_records(dir.path()), [serde_json::json!("w-a")]);

    let remove = serde_json::json!({ "op": "remove", "type": "window", "id": "w-a" });
    put_with(&app, serde_json::json!([remove])).await;
    assert_eq!(kept_records(dir.path()), Vec::<serde_json::Value>::new());
}
