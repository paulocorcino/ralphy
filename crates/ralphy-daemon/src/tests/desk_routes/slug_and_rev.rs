use super::*;

/// A desk saved by an older release still names a former slug on disk; the
/// daemon converts it when it starts, so the project's consoles come back
/// to it (ADR-0099 D4).
#[tokio::test]
async fn a_desk_under_a_former_slug_is_served_under_its_key_after_start() {
    let dir = tempfile::tempdir().unwrap();
    let mut stale = desk::DeskStore::default();
    stale.windows.push(desk::DeskRecord {
        id: "w1".into(),
        repo: "path-abc".into(),
        rect: desk::DeskRect {
            left: 1.0,
            top: 1.0,
            width: 300.0,
            height: 200.0,
        },
        ..desk::DeskRecord::default()
    });
    stale.checkouts.insert("path-abc".into(), "wt-a".into());
    desk::save_to(&stale, &dir.path().join("desk.toml")).unwrap();
    registry_with_former_slug(dir.path());

    let body = desk_get(dir.path()).await;
    assert!(
        body.contains(r#""repo":"owner/repo""#) && !body.contains("path-abc"),
        "the record follows the key: {body}"
    );
    assert!(
        body.contains(r#""checkouts":{"owner/repo":"wt-a"}"#),
        "the selection follows the key: {body}"
    );
}

/// `rev` rises with each write that changes the desk, and only then; both
/// verbs serve it.
#[tokio::test]
async fn rev_rises_only_when_a_write_changes_the_desk() {
    let dir = tempfile::tempdir().unwrap();
    let res = desk_put(
        dir.path(),
        serde_json::json!([create(
            "window",
            &window_json("w-1", &serde_json::json!(7), false)
        )]),
    )
    .await;
    assert_eq!(reply_json(res).await["rev"], 1);
    let noop = serde_json::json!([set("window", "w-1", &serde_json::json!({ "max": false }))]);
    let res = desk_put(dir.path(), noop).await;
    assert_eq!(reply_json(res).await["rev"], 1, "a no-op leaves rev");
    let res = desk_put(
        dir.path(),
        serde_json::json!([set("window", "w-1", &serde_json::json!({ "max": true }))]),
    )
    .await;
    assert_eq!(reply_json(res).await["rev"], 2);
    let served: serde_json::Value = serde_json::from_str(&desk_get(dir.path()).await).unwrap();
    assert_eq!(served["rev"], 2, "the GET serves it");
}

/// A resend of a batch the daemon already applied (the reply was lost) must
/// not undo a change another device made in between.
#[tokio::test]
async fn a_resend_with_an_old_seq_does_not_undo_a_later_change() {
    let dir = tempfile::tempdir().unwrap();
    desk_put(
        dir.path(),
        serde_json::json!([create(
            "window",
            &window_json("w-1", &serde_json::json!(7), false)
        )]),
    )
    .await;
    let to = |left: f64| {
        serde_json::json!([set(
            "window",
            "w-1",
            &serde_json::json!({ "rect": rect_at(left) })
        )])
    };
    // The phone's batch lands; its reply is lost.
    let res = tab_put(dir.path(), "seq-phone", 4, to(400.0)).await;
    assert_eq!(res.status(), StatusCode::OK);
    // The PC moves the window again.
    tab_put(dir.path(), "seq-pc", 1, to(200.0)).await;
    // The phone resends the same batch, with the same number.
    let res = tab_put(dir.path(), "seq-phone", 4, to(400.0)).await;
    assert_eq!(res.status(), StatusCode::OK);
    assert_eq!(
        reply_json(res).await["windows"][0]["rect"]["left"],
        200.0,
        "the reply is the current desk"
    );
    assert_eq!(desk_on_disk(dir.path()).windows[0].rect.left, 200.0);
    // A higher number from the same tab applies.
    tab_put(dir.path(), "seq-phone", 5, to(300.0)).await;
    assert_eq!(desk_on_disk(dir.path()).windows[0].rect.left, 300.0);
}
