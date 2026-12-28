//! Who may read the route.

use axum::http::StatusCode;
use ralphy_daemon::auth::{AuthPolicy, AuthState};
use ralphy_daemon::epoch::SessionEpoch;

use crate::{Daemon, Fake};

const TOKEN: &str = "peer-token";

#[tokio::test]
async fn a_bearer_reads_only_the_local_list() {
    let engine = Fake::new("docker", "1.44");
    let policy = AuthPolicy::Bearer(TOKEN.to_owned());
    let auth = AuthState::fixed(policy, SessionEpoch::in_memory_detached());
    let daemon = Daemon::new([engine.place()], auth);

    let refused = [
        ("/api/containers?local=1", "wrong", StatusCode::UNAUTHORIZED),
        ("/api/containers", TOKEN, StatusCode::FORBIDDEN),
        ("/api/containers?local=0", TOKEN, StatusCode::FORBIDDEN),
        ("/api/containers?fresh=1", TOKEN, StatusCode::FORBIDDEN),
        ("/api/containers?only=state", TOKEN, StatusCode::FORBIDDEN),
    ];
    for (path, token, wanted) in refused {
        let (status, body) = daemon.get(path, Some(token)).await;
        assert_eq!(status, wanted, "{path}: {body}");
        assert!(body.is_string(), "a refusal holds no list: {body}");
    }
    assert_eq!(engine.log(), "", "a refused caller asks no engine");

    let (status, reply) = daemon.get("/api/containers?local=1", Some(TOKEN)).await;
    assert_eq!(status, StatusCode::OK, "{reply}");
    assert_eq!(reply["daemons"][0]["engines"][0]["state"], "ready");
}
