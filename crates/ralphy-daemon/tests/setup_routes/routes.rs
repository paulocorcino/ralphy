use std::path::Path;

use super::*;

#[tokio::test]
async fn a_rename_through_the_setup_changes_the_identity() {
    let daemon = Daemon::new(Policy::Localhost);
    let cookie = daemon.trade().await;
    let resp = daemon
        .send(
            "POST",
            "/api/setup/identity",
            "name=kiln&avatar=2",
            Some(&cookie),
        )
        .await;
    assert_eq!(resp.status(), StatusCode::OK);

    let shown = daemon.send("GET", "/api/identity", "", None).await;
    let body = body_text(shown).await;
    assert!(body.contains("\"name\":\"kiln\""), "{body}");
    let avatar = identity::AVATARS.get(2).copied().unwrap_or_default();
    assert!(body.contains(avatar), "the avatar is the third one: {body}");
    let on_disk = identity::load_from(&daemon.store.path().join("daemon.toml"))
        .expect("read the identity")
        .expect("an identity");
    assert_eq!(on_disk.name, "kiln");
    assert_eq!(
        on_disk.id, daemon.identity.id,
        "a rename keeps the daemon id"
    );
}

#[tokio::test]
async fn an_invalid_name_is_refused_with_its_reason() {
    let daemon = Daemon::new(Policy::Localhost);
    let cookie = daemon.trade().await;
    let resp = daemon
        .send(
            "POST",
            "/api/setup/identity",
            "name=run&avatar=0",
            Some(&cookie),
        )
        .await;
    assert_eq!(resp.status(), StatusCode::BAD_REQUEST);
    let body = body_text(resp).await;
    assert!(body.contains("reserved"), "{body}");
    let on_disk = identity::load_from(&daemon.store.path().join("daemon.toml"))
        .expect("read the identity")
        .expect("an identity");
    assert_eq!(on_disk.name, daemon.identity.name, "the name is unchanged");
}

/// Each ok reply of a setup route is the shared reply file the UI tests read.
#[tokio::test]
async fn every_setup_reply_matches_its_shared_file() {
    let daemon = Daemon::new(Policy::Localhost);
    let code = format!("code={}", daemon.code());
    let traded = daemon.send("POST", "/api/setup/code", &code, None).await;
    let cookie = setup_cookie(&traded, &daemon.setup_cookie_name());
    let mut replies = vec![("/api/setup/code", traded)];
    for (method, path, body) in [
        ("GET", "/api/setup", ""),
        ("POST", "/api/setup/identity", "name=kiln&avatar=2"),
        ("POST", "/api/setup/step", "step=name&outcome=done"),
        ("POST", "/api/setup/finish", ""),
    ] {
        let resp = daemon.send(method, path, body, cookie.as_deref()).await;
        replies.push((path, resp));
    }
    for (path, resp) in replies {
        assert_eq!(resp.status(), StatusCode::OK, "{path}");
        let reply = serde_json::from_str(&body_text(resp).await).expect("a JSON reply");
        golden::check(&path.trim_start_matches('/').replace('/', "-"), reply, &[]);
    }
}

/// The audit lines of `store` whose `event` is `kind`.
fn audit_lines(store: &Path, kind: &str) -> usize {
    let text = std::fs::read_to_string(store.join("daemon-audit.jsonl")).unwrap_or_default();
    text.lines()
        .filter_map(|l| serde_json::from_str::<serde_json::Value>(l).ok())
        .filter(|v| v["event"] == kind)
        .count()
}

#[tokio::test]
async fn the_setup_start_and_end_are_in_the_audit_log() {
    let daemon = Daemon::new(Policy::Localhost);
    let cookie = daemon.trade().await;
    let resp = daemon
        .send("POST", "/api/setup/finish", "", Some(&cookie))
        .await;
    assert_eq!(resp.status(), StatusCode::OK);
    assert_eq!(audit_lines(daemon.store.path(), "setup_started"), 1);
    assert_eq!(audit_lines(daemon.store.path(), "setup_finished"), 1);
}

#[tokio::test]
async fn the_setup_routes_answer_conflict_after_the_setup_is_done() {
    let daemon = Daemon::new(Policy::Localhost);
    let code = daemon.code();
    let cookie = daemon.trade().await;
    let resp = daemon
        .send("POST", "/api/setup/finish", "", Some(&cookie))
        .await;
    assert_eq!(resp.status(), StatusCode::OK);
    let again = daemon
        .send("POST", "/api/setup/code", &format!("code={code}"), None)
        .await;
    assert_eq!(again.status(), StatusCode::CONFLICT);
    assert!(
        !daemon.store.path().join("setup-code").exists(),
        "the finish deletes the setup code"
    );
    for (method, path, body) in [
        ("GET", "/api/setup", ""),
        ("POST", "/api/setup/identity", "name=kiln&avatar=1"),
    ] {
        let resp = daemon.send(method, path, body, Some(&cookie)).await;
        assert_eq!(
            resp.status(),
            StatusCode::CONFLICT,
            "{method} {path} with the old setup cookie"
        );
    }
}

#[tokio::test]
async fn over_https_the_setup_cookie_is_secure_and_the_finish_clears_it() {
    let daemon = Daemon::new(Policy::Localhost);
    let name = daemon.setup_cookie_name();
    let code = format!("code={}", daemon.code());
    let traded = daemon
        .send_over(Scheme::Https, "POST", "/api/setup/code", &code, None)
        .await;
    assert_eq!(traded.status(), StatusCode::OK);
    let line = setup_cookie_line(&traded, &name).expect("the trade sets a setup cookie");
    assert!(line.split("; ").any(|a| a == "Secure"), "{line}");
    let pair = line.split(';').next().unwrap_or_default().to_owned();

    let finish = daemon
        .send_over(Scheme::Https, "POST", "/api/setup/finish", "", Some(&pair))
        .await;
    assert_eq!(finish.status(), StatusCode::OK);
    let cleared = setup_cookie_line(&finish, &name).expect("the finish clears the setup cookie");
    assert!(cleared.contains("Max-Age=0"), "{cleared}");
}
