use super::*;

#[tokio::test]
async fn a_setup_route_without_the_setup_cookie_is_refused_on_every_policy() {
    for policy in [Policy::Localhost, Policy::Bearer, Policy::Session] {
        let daemon = Daemon::new(policy);
        let guarded = daemon.send("GET", "/api/identity", "", None).await;
        assert_eq!(
            guarded.status(),
            StatusCode::OK,
            "{policy:?}: the policy's credential passes the guard"
        );
        for (method, path, body) in [
            ("GET", "/api/setup", ""),
            ("POST", "/api/setup/identity", "name=kiln&avatar=1"),
            ("POST", "/api/setup/step", "step=name&outcome=done"),
            ("POST", "/api/setup/finish", ""),
        ] {
            let resp = daemon.send(method, path, body, None).await;
            assert_eq!(
                resp.status(),
                StatusCode::UNAUTHORIZED,
                "{policy:?}: {method} {path} with no setup cookie"
            );
        }
        let state = setup::read_state(daemon.store.path()).expect("read the setup state");
        assert!(!state.is_done(), "{policy:?}: the setup is still pending");
    }
}

#[tokio::test]
async fn a_wrong_setup_code_is_refused() {
    let daemon = Daemon::new(Policy::Localhost);
    let resp = daemon
        .send("POST", "/api/setup/code", "code=0123456789abcdef", None)
        .await;
    assert_eq!(resp.status(), StatusCode::UNAUTHORIZED);
    assert!(
        !any_setup_cookie(&resp),
        "a wrong code sets no setup cookie"
    );
}

#[tokio::test]
async fn repeated_wrong_setup_codes_are_throttled() {
    let daemon = Daemon::new(Policy::Localhost);
    for attempt in 1..=5 {
        let resp = daemon
            .send("POST", "/api/setup/code", "code=wrong", None)
            .await;
        assert_eq!(resp.status(), StatusCode::UNAUTHORIZED, "attempt {attempt}");
    }
    let sixth = daemon
        .send("POST", "/api/setup/code", "code=wrong", None)
        .await;
    assert_eq!(sixth.status(), StatusCode::TOO_MANY_REQUESTS);
    assert!(
        sixth.headers().contains_key(header::RETRY_AFTER),
        "a throttled answer says when to try again"
    );
    let right = daemon
        .send(
            "POST",
            "/api/setup/code",
            &format!("code={}", daemon.code()),
            None,
        )
        .await;
    assert_eq!(
        right.status(),
        StatusCode::TOO_MANY_REQUESTS,
        "the right code waits for the lockout too"
    );
    assert!(
        !any_setup_cookie(&right),
        "a throttled trade sets no cookie"
    );
}

#[tokio::test]
async fn the_setup_code_in_a_query_string_is_ignored() {
    let daemon = Daemon::new(Policy::Localhost);
    let path = format!("/api/setup/code?code={}", daemon.code());
    let resp = daemon.send("POST", &path, "", None).await;
    assert!(
        resp.status().is_client_error(),
        "a code in the query string is not read: {}",
        resp.status()
    );
    assert!(!any_setup_cookie(&resp), "no setup cookie");
}

#[tokio::test]
async fn a_right_setup_code_sets_the_setup_cookie() {
    let daemon = Daemon::new(Policy::Localhost);
    let resp = daemon
        .send(
            "POST",
            "/api/setup/code",
            &format!("code={}", daemon.code()),
            None,
        )
        .await;
    assert_eq!(resp.status(), StatusCode::OK);
    let line = setup_cookie_line(&resp, &daemon.setup_cookie_name())
        .expect("the setup cookie is named for the daemon id");
    assert!(line.contains("HttpOnly"), "{line}");
    assert!(line.contains("SameSite=Strict"), "{line}");
    let pair = line.split(';').next().unwrap_or_default().to_owned();

    let state = daemon.send("GET", "/api/setup", "", Some(&pair)).await;
    assert_eq!(state.status(), StatusCode::OK);
    let body = body_text(state).await;
    assert!(body.contains("\"status\":\"pending\""), "{body}");
}
