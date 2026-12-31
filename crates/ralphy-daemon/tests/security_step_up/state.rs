//! What `GET /api/security/state` says of a change before it is made.

use super::*;

/// What the state says before the removal is what a browser with no token meets after it. A login
/// that stays on refuses its "off" before it takes the code, so the removal can still use it.
pub(super) async fn the_state_says_when_removing_the_app_shuts_the_browser_out() {
    // (the bind, the token required on loopback, whether the browser is shut out, what keeps the
    // login on)
    for (bind, require_token, shut_out, kept_by) in [
        ("100.64.0.1:7257", false, true, Some("access-token")),
        ("127.0.0.1:7257", true, true, Some("access-token")),
        ("127.0.0.1:7257", false, false, None),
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
        let state =
            AuthState::boot(bound, None, epoch.clone(), &[], None).expect("boot the daemon");
        assert_eq!(state.policy().name(), "session", "{bind} {require_token}");
        let logins = epoch.get();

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
        let kept = reply.get("login_kept_by");
        assert_eq!(kept, Some(&kept_by.into()), "{bind}: {reply}");

        if kept_by.is_some() {
            let off = format!("enable=false&code={}", code(0));
            let off = with_token(post_form("/api/security/require-login", off));
            let resp = app(&state).oneshot(off).await.unwrap();
            assert_eq!(resp.status(), StatusCode::CONFLICT, "{bind}");
            assert_eq!(epoch.get(), logins, "no login ended: {bind}");
            assert!(ralphy_daemon::auth::require_login_enabled_in(dir.path()));
        }

        let remove = post_form("/api/security/totp/revoke", format!("code={}", code(0)));
        let resp = app(&state).oneshot(with_token(remove)).await.unwrap();
        assert_eq!(resp.status(), StatusCode::OK, "{bind} {require_token}");
        let page = app(&state).oneshot(get("/api/session")).await.unwrap();
        let refused = page.status() == StatusCode::UNAUTHORIZED;
        assert_eq!(refused, shut_out, "{bind} {require_token}");
    }
}

/// While the daemon has a public name, neither way to remove the login takes the code; without the
/// name the same code removes the app.
pub(super) async fn a_public_name_refuses_before_it_takes_the_code() {
    let dir = tempfile::tempdir().expect("make the store folder");
    std::env::set_var("RALPHY_DAEMON_DIR", dir.path());
    let state = AuthState::localhost();
    arm_seed(dir.path());
    let toml = dir.path().join("daemon.toml");
    let names = ["ralphy.example.com".to_owned()];
    ralphy_daemon::listen::store_public_names(&toml, &names).expect("store the name");
    let once = code(0);
    let remove = || post_form("/api/security/totp/revoke", format!("code={once}"));
    let off = format!("enable=false&code={once}");
    for refused in [post_form("/api/security/require-login", off), remove()] {
        let path = refused.uri().to_string();
        let resp = app(&state).oneshot(refused).await.unwrap();
        assert_eq!(resp.status(), StatusCode::CONFLICT, "{path}");
        assert!(seed_armed(dir.path()), "{path}");
    }
    ralphy_daemon::listen::store_public_names(&toml, &[]).expect("remove the name");
    let resp = app(&state).oneshot(remove()).await.unwrap();
    assert_eq!(resp.status(), StatusCode::OK, "the code was not spent");
    assert!(!seed_armed(dir.path()));
}
