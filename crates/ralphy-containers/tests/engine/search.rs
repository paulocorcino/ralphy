//! The search for engines, and what it says about each one.

use std::path::Path;
use std::time::Duration;

use ralphy_containers::{
    EngineAnswer, EngineKind, EngineReason, EngineSearch, EngineState, Limits, Place, TunnelCommand,
};
use tokio::net::TcpListener;
use tokio::time::Instant;

use crate::{Fake, PATIENCE};

/// Longer than the fake takes to start on a busy machine.
fn patient() -> Limits {
    Limits {
        search: PATIENCE,
        ..Limits::default()
    }
}

/// What the view reads after a search of `places`.
async fn answers(places: impl IntoIterator<Item = Place>, limits: Limits) -> Vec<EngineAnswer> {
    let found = EngineSearch::of(places, limits).run().await;
    let mut answers = Vec::new();
    for engine in found.expect("no settings are read here").engines {
        answers.push(engine.read().await);
    }
    answers
}

/// An address of this system where nothing is.
fn missing(name: &str) -> String {
    if cfg!(windows) {
        format!("npipe:////./pipe/ralphy-check-{name}")
    } else {
        format!("unix:///ralphy-check-{name}.sock")
    }
}

#[tokio::test]
async fn a_hung_endpoint_ends_the_search_at_its_limit() {
    let hung = Fake::new("podman", "1.40").with("--delay", "/_ping=600000");
    let good = Fake::new("docker", "1.44");
    let limits = Limits {
        call: Duration::from_secs(600),
        tunnel_health: Duration::from_secs(600),
        search: Duration::from_secs(5),
        ..Limits::default()
    };
    let started = Instant::now();
    let search = EngineSearch::of([hung.place(), good.place()], limits);
    let found = tokio::time::timeout(PATIENCE, search.run()).await;
    let found = found.expect("the search ends").expect("it has its places");
    assert!(
        started.elapsed() >= limits.search,
        "it waited for its limit"
    );

    let states: Vec<_> = found.tried.iter().map(|tried| tried.state).collect();
    assert_eq!(states, [EngineState::NotReachable, EngineState::Ready]);
    let hung = found.engines.first().expect("the hung engine has a row");
    assert_eq!(hung.read().await.reason, Some(EngineReason::TimedOut));
}

#[tokio::test]
async fn two_endpoints_of_one_engine_are_one_engine() {
    // Each fake is an address of its own. The Podman one says a new ID in each
    // answer, as Podman does.
    let fakes = ["docker", "podman", "docker", "podman"].map(|name| Fake::new(name, "1.40"));
    let places = fakes.each_ref().map(Fake::place);
    let first = answers(places.clone(), patient()).await;
    let kinds: Vec<_> = first.iter().map(|engine| engine.kind).collect();
    assert_eq!(kinds, [EngineKind::WslContainers, EngineKind::Podman]);
    for fake in &fakes {
        assert_eq!(fake.count("GET /v1.40/info"), 1, "each address was asked");
    }

    let ids = |answers: &[EngineAnswer]| -> Vec<_> {
        answers.iter().map(|engine| engine.id.clone()).collect()
    };
    let again = answers(places, patient()).await;
    assert_eq!(ids(&again), ids(&first), "an ID stays the same");
    assert!(ids(&first).iter().all(Option::is_some), "{first:?}");
    assert!(!format!("{first:?}").contains("forbidden"), "{first:?}");
}

#[tokio::test]
async fn a_remote_endpoint_is_not_supported_and_never_called() {
    let listener = TcpListener::bind("127.0.0.1:0").await.expect("a free port");
    let port = listener.local_addr().expect("it has an address").port();
    let remote = Place::named(&format!("tcp://me:secret@127.0.0.1:{port}/x"));
    let pipe = Place::named("npipe:////server/pipe/docker_engine");
    let found = answers([remote, pipe], patient()).await;

    let rows: Vec<_> = found
        .iter()
        .map(|engine| (engine.state, engine.reason, engine.endpoint.as_deref()))
        .collect();
    let not_here = Some(EngineReason::NotOnThisMachine);
    let shown = format!("tcp://127.0.0.1:{port}");
    assert_eq!(
        rows,
        [
            (EngineState::NotSupported, not_here, Some(shown.as_str())),
            (
                EngineState::NotSupported,
                not_here,
                Some("npipe:////server/pipe/docker_engine")
            ),
        ]
    );

    // The first caller of the listener is this one, so the search was none.
    let own = tokio::net::TcpStream::connect(("127.0.0.1", port)).await;
    let own = own.expect("the listener takes a call");
    let (_, caller) = listener.accept().await.expect("a call came");
    assert_eq!(caller, own.local_addr().expect("it has an address"));
}

#[tokio::test]
async fn each_failure_has_its_own_engine_state() {
    let folder = tempfile::tempdir().expect("this test needs a temp dir");
    std::fs::write(folder.path().join("version.json"), "[]").expect("a file is written");
    let none = Vec::<String>::new;
    let status = |status| Fake::new("docker", "1.44").with("--status", status);
    let (stopped, refused) = (status("/version=500"), status("/version=503"));
    let bad = Fake::serving(folder.path(), "1.44");
    let slow = Fake::new("docker", "1.44").with("--delay", "/_ping=600000");
    // A folder is no program: the system refuses to start it.
    let no_access = Place::tunnel(TunnelCommand::new(folder.path(), none()));
    let not_reachable = EngineState::NotReachable;
    let rows = [
        (stopped.place(), EngineState::Stopped, None),
        (no_access, EngineState::NoAccess, None),
        (
            Place::usual(&missing("podman")).with_program(true),
            EngineState::SocketOff,
            None,
        ),
        (refused.place(), not_reachable, Some(EngineReason::Refused)),
        (bad.place(), not_reachable, Some(EngineReason::BadAnswer)),
        (slow.place(), not_reachable, Some(EngineReason::TimedOut)),
    ];
    let limits = Limits {
        tunnel_health: Duration::from_secs(5),
        ..patient()
    };
    for (place, state, reason) in rows {
        let found = answers([place.clone()], limits).await;
        let found: Vec<_> = found.iter().map(|one| (one.state, one.reason)).collect();
        assert_eq!(found, [(state, reason)], "{place:?}");
    }
}

#[tokio::test]
async fn an_engine_that_is_not_installed_has_a_row_only_beside_another_one() {
    let docker = || Place::named(&missing("docker"));
    assert_eq!(answers([docker()], patient()).await, []);

    // Both are Docker by their addresses, and the second is one to show.
    let remote = Place::named("tcp://10.0.0.7:2375");
    let states = |found: Vec<EngineAnswer>| -> Vec<_> {
        found.into_iter().map(|engine| engine.state).collect()
    };
    let found = answers([docker(), remote.clone()], patient()).await;
    assert_eq!(
        states(found),
        [EngineState::NotInstalled, EngineState::NotSupported]
    );
    let usual = Place::usual(&missing("docker"));
    let found = answers([usual, remote], patient()).await;
    assert_eq!(states(found), [EngineState::NotSupported]);
}

#[tokio::test]
async fn a_podman_engine_with_cgroupfs_is_limited() {
    let fixtures = tempfile::tempdir().expect("this test needs a temp dir");
    let recorded = Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/fixtures/podman");
    for name in ["version", "info", "containers_json"] {
        let file = format!("{name}.json");
        let text = std::fs::read_to_string(recorded.join(&file)).expect("a fixture reads");
        let text = text.replace("\"systemd\"", "\"cgroupfs\"");
        std::fs::write(fixtures.path().join(file), text).expect("a fixture is written");
    }
    // Docker has the same manager here, and its stats are right.
    let rows = [
        (Fake::serving(fixtures.path(), "1.40"), true),
        (Fake::new("podman", "1.40"), false),
        (Fake::new("docker", "1.44"), false),
    ];
    for (fake, limited) in rows {
        let found = answers([fake.place()], patient()).await;
        let found: Vec<_> = found.iter().map(|one| (one.state, one.limited)).collect();
        assert_eq!(found, [(EngineState::Ready, limited)], "{fake:?}");
    }
}

#[tokio::test]
async fn an_engine_that_stops_after_the_search_says_why() {
    let fake = Fake::new("docker", "1.44").with("--status", "/containers/json=500");
    let found = answers([fake.place()], patient()).await;
    let engine = found.first().expect("the engine has a row");
    assert_eq!(engine.state, EngineState::Stopped);
    assert_eq!(engine.version.as_deref(), Some("25.0.3"));
}

#[tokio::test]
async fn an_engine_whose_address_is_gone_after_the_search_is_stopped() {
    // A second name of the fake in the build folder: a rename takes it away.
    let folder = tempfile::tempdir_in(env!("CARGO_TARGET_TMPDIR")).expect("a temp dir");
    let program = folder
        .path()
        .join("tunnel")
        .with_extension(std::env::consts::EXE_EXTENSION);
    std::fs::hard_link(env!("CARGO_BIN_EXE_engine_test_child"), &program).expect("a link");
    let fake = Fake::new("docker", "1.44");
    let place = Place::tunnel(TunnelCommand::new(&program, fake.arguments.clone()));
    // No tunnel is kept, so the read must start the program again.
    let limits = Limits {
        idle_tunnels: 0,
        ..patient()
    };
    let found = EngineSearch::of([place], limits).run().await;
    let found = found.expect("no settings are read here").engines;
    let engine = found.first().expect("the engine has a row");

    std::fs::rename(&program, folder.path().join("gone")).expect("the name goes");
    let answer = engine.read().await;
    assert_eq!(
        (answer.state, answer.reason, answer.version.as_deref()),
        (EngineState::Stopped, None, Some("25.0.3"))
    );
}
