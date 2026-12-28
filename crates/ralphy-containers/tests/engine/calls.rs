//! The negotiation, the limits and the failures of a call.

use std::time::{Duration, Instant};

use ralphy_containers::{Endpoint, Engine, EngineError, EngineKind, Limits, Transport};

use crate::{Fake, PATIENCE};

#[tokio::test]
async fn every_engine_is_negotiated_before_its_first_call() {
    for (engine, api) in [("podman", "1.40"), ("docker", "1.44"), ("docker", "1.49")] {
        let fake = Fake::new(engine, api);
        let connected = fake.connect(Limits::default()).await;
        let engine = connected.expect("the fake negotiates and answers a ping");
        engine.facts().await.expect("the fake has the facts");
        // The fake refuses a version over its own, so a call that came before
        // the negotiation fails, and its request is in this list.
        assert_eq!(
            fake.requests(),
            [
                "GET /version".to_owned(),
                format!("GET /v{api}/_ping"),
                format!("GET /v{api}/version"),
                format!("GET /v{api}/info"),
            ]
        );
    }
}

#[tokio::test]
async fn an_engine_says_its_kind_and_its_size() {
    let rows = [
        (
            "docker",
            EngineKind::WslContainers,
            "25.0.3",
            12,
            16_729_772_032,
        ),
        ("podman", EngineKind::Podman, "3.4.4", 8, 16_700_000_000),
    ];
    for (name, kind, version, cpus, memory) in rows {
        let fake = Fake::new(name, "1.40");
        let engine = fake.connect(Limits::default()).await.expect("it connects");
        let facts = engine.facts().await.expect("the fake has the facts");
        assert_eq!(facts.kind, kind);
        assert_eq!(facts.version.as_deref(), Some(version));
        assert_eq!(facts.cpus, Some(cpus));
        assert_eq!(facts.memory, Some(memory));
        assert!(!format!("{facts:?}").contains("forbidden"), "{facts:?}");
    }
}

#[tokio::test]
async fn a_call_ends_at_its_time_limit() {
    // The headers come at once and the body never does: a limit that ends at
    // the headers does not see it.
    let fake = Fake::new("docker", "1.44").with("--delay", "/containers/json=600000");
    let limits = Limits {
        call: Duration::from_millis(500),
        ..Limits::default()
    };
    let engine = fake.connect(limits).await.expect("a ping has no delay");
    let started = Instant::now();
    let listed = tokio::time::timeout(PATIENCE, engine.containers()).await;
    assert_eq!(listed, Ok(Err(EngineError::TimedOut)));
    assert!(started.elapsed() >= limits.call, "it waited for its limit");
}

#[tokio::test]
async fn an_engine_that_does_not_answer_a_ping_is_not_connected() {
    let fake = Fake::new("docker", "1.44").with("--delay", "/_ping=600000");
    let limits = Limits {
        call: Duration::from_secs(600),
        tunnel_health: Duration::from_millis(500),
        ..Limits::default()
    };
    let connected = tokio::time::timeout(PATIENCE, fake.connect(limits)).await;
    let refused = connected.expect("the health limit ends it").err();
    assert_eq!(refused, Some(EngineError::TimedOut));
}

#[tokio::test]
async fn an_engine_that_refuses_a_call_says_why() {
    let rows = [
        ("/version=500", EngineError::Stopped),
        ("/version=503", EngineError::Refused { status: 503 }),
    ];
    for (status, wanted) in rows {
        let fake = Fake::new("docker", "1.44").with("--status", status);
        let refused = fake.connect(Limits::default()).await.err();
        assert_eq!(refused, Some(wanted), "{status}");
    }
}

#[tokio::test]
async fn a_socket_that_does_not_exist_is_not_installed() {
    let address = if cfg!(windows) {
        "npipe:////./pipe/ralphy-check-no-such-engine"
    } else {
        "unix:///ralphy-check-no-such-engine.sock"
    };
    let endpoint = Endpoint::parse(address).expect("a local address");
    let connected = Engine::connect(Transport::Socket(endpoint), Limits::default()).await;
    assert_eq!(connected.err(), Some(EngineError::NotInstalled));
}
