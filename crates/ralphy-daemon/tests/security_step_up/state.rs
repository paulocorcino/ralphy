//! What `GET /api/security/state` says of a change before it is made.

use super::*;

/// What the state says before the removal is what a browser with no token meets after it.
pub(super) async fn the_state_says_when_removing_the_app_shuts_the_browser_out() {
    // (the bind, the token required on loopback, whether the browser is shut out)
    for (bind, require_token, shut_out) in [
        ("100.64.0.1:7257", false, true),
        ("127.0.0.1:7257", true, true),
        ("127.0.0.1:7257", false, false),
    ] {
        let dir = tempfile::tempdir().expect("make the store folder");
        std::env::set_var("RALPHY_DAEMON_DIR", dir.path());
        arm_seed(dir.path());
        ralphy_daemon::auth::save_token_to("tok", &ralphy_daemon::auth::token_path_in(dir.path()))
            .expect("save the token");
        ralphy_daemon::auth::set_require_login_in(dir.path(), true).expect("turn the login on");
        ralphy_daemon::auth::set_require_token_in(dir.path(), require_token)
            .expect("set the marker");
        let bound = bind.parse().expect("a valid address");
        let epoch = SessionEpoch::in_memory_detached();
        let state = AuthState::boot(bound, None, epoch, &[], None).expect("boot the daemon");
        assert_eq!(state.policy().name(), "session", "{bind} {require_token}");

        let with_token = |mut req: Request<Body>| {
            let bearer = header::HeaderValue::from_static("Bearer tok");
            req.headers_mut().insert(header::AUTHORIZATION, bearer);
            req
        };
        let ask = with_token(get("/api/security/state"));
        let resp = app(&state).oneshot(ask).await.unwrap();
        let reply: serde_json::Value =
            serde_json::from_str(&body_string(resp).await).expect("the state is JSON");
        let said = reply.get("app_removal_locks_out");
        assert_eq!(said, Some(&shut_out.into()), "{bind}: {reply}");

        let remove = post_form("/api/security/totp/revoke", format!("code={}", code(0)));
        let resp = app(&state).oneshot(with_token(remove)).await.unwrap();
        assert_eq!(resp.status(), StatusCode::OK, "{bind} {require_token}");
        let page = app(&state).oneshot(get("/api/session")).await.unwrap();
        let refused = page.status() == StatusCode::UNAUTHORIZED;
        assert_eq!(refused, shut_out, "{bind} {require_token}");
    }
}
