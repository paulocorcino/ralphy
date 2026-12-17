use super::routes::audit_lines;
use super::*;

#[tokio::test]
async fn the_setup_status_needs_no_setup_cookie() {
    let daemon = Daemon::new(Policy::Localhost);
    let resp = daemon.send("GET", "/api/setup/status", "", None).await;
    assert_eq!(resp.status(), StatusCode::OK);
    let reply: serde_json::Value =
        serde_json::from_str(&body_text(resp).await).expect("a JSON reply");
    assert_eq!(
        reply,
        serde_json::json!({
            "pending": true,
            "next_step": "name",
            "this_page_has_setup": false,
        })
    );
    golden::check("api-setup-status", reply, &[]);

    let cookie = daemon.trade().await;
    let held = daemon
        .send("GET", "/api/setup/status", "", Some(&cookie))
        .await;
    let held: serde_json::Value =
        serde_json::from_str(&body_text(held).await).expect("a JSON reply");
    assert_eq!(held["this_page_has_setup"], true, "{held}");

    daemon
        .send(
            "POST",
            "/api/setup/step",
            "step=name&outcome=skipped",
            Some(&cookie),
        )
        .await;
    let next = daemon
        .send("GET", "/api/setup/status", "", Some(&cookie))
        .await;
    let next: serde_json::Value =
        serde_json::from_str(&body_text(next).await).expect("a JSON reply");
    assert_eq!(next["next_step"], "security", "{next}");
}

#[tokio::test]
async fn the_setup_status_is_behind_the_bind_policy() {
    let mut daemon = Daemon::new(Policy::Session);
    daemon.credential = None;
    for path in ["/api/setup/status", "/api/setup/open", "/api/setup/dismiss"] {
        let method = if path.ends_with("status") {
            "GET"
        } else {
            "POST"
        };
        let resp = daemon.send(method, path, "", None).await;
        assert_eq!(resp.status(), StatusCode::UNAUTHORIZED, "{path}");
    }
    let state = setup::read_state(daemon.store.path()).expect("read the setup state");
    assert!(
        !state.is_done(),
        "a refused dismiss leaves the setup pending"
    );
}

#[tokio::test]
async fn the_setup_status_holds_no_code() {
    let daemon = Daemon::new(Policy::Localhost);
    let code = daemon.code();
    let cookie = daemon.trade().await;
    for held in [None, Some(cookie.as_str())] {
        let resp = daemon.send("GET", "/api/setup/status", "", held).await;
        let headers = format!("{:?}", resp.headers());
        let body = body_text(resp).await;
        assert!(!body.contains(&code), "the body holds the code");
        assert!(!headers.contains(&code), "a header holds the code");
    }
}

#[tokio::test]
async fn dismissing_the_setup_marks_it_done() {
    let daemon = Daemon::new(Policy::Localhost);
    let resp = daemon.send("POST", "/api/setup/dismiss", "", None).await;
    assert_eq!(resp.status(), StatusCode::OK);
    let ended: serde_json::Value =
        serde_json::from_str(&body_text(resp).await).expect("a JSON reply");
    golden::check("api-setup-dismiss", ended, &[]);

    let status = daemon.send("GET", "/api/setup/status", "", None).await;
    let status: serde_json::Value =
        serde_json::from_str(&body_text(status).await).expect("a JSON reply");
    assert_eq!(status["pending"], false, "{status}");
    assert_eq!(status["next_step"], serde_json::Value::Null, "{status}");
    assert!(
        !daemon.store.path().join("setup-code").exists(),
        "the dismiss deletes the setup code"
    );
    assert_eq!(audit_lines(daemon.store.path(), "setup_finished"), 1);

    let again = daemon.send("POST", "/api/setup/dismiss", "", None).await;
    assert_eq!(again.status(), StatusCode::CONFLICT);
}

/// A page the bind policy admits has the whole ADE: it opens the setup with
/// no code, and only while the setup is pending.
#[tokio::test]
async fn a_page_the_bind_policy_admits_opens_the_setup_with_no_code() {
    let daemon = Daemon::new(Policy::Localhost);
    let resp = daemon.send("POST", "/api/setup/open", "", None).await;
    assert_eq!(resp.status(), StatusCode::OK);
    let cookie = setup_cookie(&resp, &daemon.setup_cookie_name()).expect("a setup cookie");
    let opened: serde_json::Value =
        serde_json::from_str(&body_text(resp).await).expect("a JSON reply");
    golden::check("api-setup-open", opened, &[]);
    let state = daemon.send("GET", "/api/setup", "", Some(&cookie)).await;
    assert_eq!(
        state.status(),
        StatusCode::OK,
        "the cookie opens the setup routes"
    );
    assert_eq!(audit_lines(daemon.store.path(), "setup_started"), 1);

    let dismissed = daemon.send("POST", "/api/setup/dismiss", "", None).await;
    assert_eq!(dismissed.status(), StatusCode::OK);
    let again = daemon.send("POST", "/api/setup/open", "", None).await;
    assert_eq!(
        again.status(),
        StatusCode::CONFLICT,
        "a done setup does not open"
    );
}
