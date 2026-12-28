//! The wire words of an engine and of the end of a log, as replies that the UI
//! tests read.

use std::iter::successors;

use ralphy_containers::{EngineKind, EngineReason, EngineState};
use serde_json::json;

use super::{Containers, Ending, EngineKey, LogEnd, NoShell, ObjectId, Why};
use crate::mux::Sockets;

// Each match is exhaustive: a new variant does not compile until it has a place
// in its chain, and so in the list.
fn after_kind(kind: EngineKind) -> Option<EngineKind> {
    match kind {
        EngineKind::DockerLinux => Some(EngineKind::DockerWindows),
        EngineKind::DockerWindows => Some(EngineKind::Podman),
        EngineKind::Podman => Some(EngineKind::WslContainers),
        EngineKind::WslContainers => None,
    }
}

fn after_state(state: EngineState) -> Option<EngineState> {
    match state {
        EngineState::Ready => Some(EngineState::NoAccess),
        EngineState::NoAccess => Some(EngineState::Stopped),
        EngineState::Stopped => Some(EngineState::SocketOff),
        EngineState::SocketOff => Some(EngineState::NotInstalled),
        EngineState::NotInstalled => Some(EngineState::NotReachable),
        EngineState::NotReachable => Some(EngineState::NotSupported),
        EngineState::NotSupported => None,
    }
}

fn after_reason(reason: EngineReason) -> Option<EngineReason> {
    match reason {
        EngineReason::TimedOut => Some(EngineReason::Refused),
        EngineReason::Refused => Some(EngineReason::BadAnswer),
        EngineReason::BadAnswer => Some(EngineReason::NoConnection),
        EngineReason::NoConnection => Some(EngineReason::NotOnThisMachine),
        EngineReason::NotOnThisMachine => Some(EngineReason::NotOnThisSystem),
        EngineReason::NotOnThisSystem => None,
    }
}

fn after_log_end(end: LogEnd) -> Option<LogEnd> {
    match end {
        LogEnd::Ended => Some(LogEnd::NoContainer),
        LogEnd::NoContainer => Some(LogEnd::NoEngine),
        LogEnd::NoEngine => Some(LogEnd::EngineLost),
        LogEnd::EngineLost => Some(LogEnd::Off),
        LogEnd::Off => None,
    }
}

fn every<T: Copy>(first: T, after: fn(T) -> Option<T>) -> Vec<T> {
    successors(Some(first), |one| after(*one)).collect()
}

#[test]
fn the_wire_words_of_an_engine_are_shared_with_the_page() {
    let words = json!({
        "kinds": every(EngineKind::DockerLinux, after_kind),
        "states": every(EngineState::Ready, after_state),
        "reasons": every(EngineReason::TimedOut, after_reason),
    });
    crate::tests::golden::check("api-containers--words", words, &[]);
}

#[test]
fn the_end_reasons_of_a_log_are_shared_with_the_page() {
    let words = json!({ "reasons": every(LogEnd::Ended, after_log_end) });
    crate::tests::golden::check("containers-log-end--words", words, &[]);
}

#[tokio::test]
async fn a_daemon_that_stops_opens_no_shell() {
    let store = tempfile::tempdir().expect("this test needs a temp dir");
    let search = ralphy_containers::EngineSearch::default();
    let stop = tokio::sync::watch::Sender::new(true);
    let ending = Ending::new(stop.subscribe(), Sockets::default());
    let containers = Containers::with_peers(store.path(), search, None, ending);
    let engine = EngineKey::parse("engine-1").expect("a good key");
    let id = ObjectId::parse(&"a".repeat(64)).expect("a good ID");
    let refused = containers.shell(&engine, &id).await.map(drop);
    assert_eq!(refused, Err(NoShell::NotDone(Why::Ending.into())));
}
