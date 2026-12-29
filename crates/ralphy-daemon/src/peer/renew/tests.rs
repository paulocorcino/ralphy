use std::cell::Cell;

use super::*;
use crate::peer::{paired_descriptor, write_descriptor, DaemonDescription};

const FORGE: &str = "01ARZ3NDEKTSV4RRFFQ69G5FC0";

fn forge(token: &str) -> PeerDescriptor {
    let described = DaemonDescription {
        daemon_id: Some(FORGE.to_owned()),
        name: Some("forge".to_owned()),
        avatar: None,
        environment: "Linux".to_owned(),
        os: "linux".to_owned(),
        port: 7257,
        protocol_version: crate::peer::PEER_PROTOCOL_VERSION,
        require_token: true,
        autostart: true,
        running: true,
        open_consoles: Some(0),
        socket: None,
        token: Some(token.to_owned()),
    };
    paired_descriptor(&described, "forge", 7402, None).unwrap()
}

/// A store that knows `forge`, and a clock that the test moves.
struct Scene {
    _store: tempfile::TempDir,
    renewals: Renewals,
    now: Cell<Instant>,
    reads: Cell<usize>,
}

impl Scene {
    fn new() -> Scene {
        let store = tempfile::tempdir().unwrap();
        write_descriptor(store.path(), &forge("old")).unwrap();
        Scene {
            renewals: Renewals::of(store.path().to_owned()),
            _store: store,
            now: Cell::new(Instant::now()),
            reads: Cell::new(0),
        }
    }

    fn pass(&self, secs: u64) {
        self.now.set(self.now.get() + Duration::from_secs(secs));
    }

    /// `forge` refuses `token`; how many readings were made in all.
    fn refused(&self, token: &str, read: impl Fn(&Path) -> Result<Read>) -> usize {
        if self.renewals.takes_turn(FORGE, self.now.get()) {
            let read = |store: &Path, id: &str| {
                assert_eq!(id, FORGE);
                self.reads.set(self.reads.get() + 1);
                read(store)
            };
            self.renewals.ask(&forge(token), &read, &|| self.now.get());
        }
        self.reads.get()
    }

    fn accepted(&self) {
        self.renewals.accepted(FORGE, self.now.get());
    }
}

fn offline(_: &Path) -> Result<Read> {
    bail!("the host does not answer")
}

fn saves_new(store: &Path) -> Result<Read> {
    write_descriptor(store, &forge("new"))?;
    Ok(Read::Saved)
}

#[test]
fn a_refusing_peer_is_asked_with_a_backoff() {
    let scene = Scene::new();
    assert_eq!(scene.refused("old", offline), 1);
    assert_eq!(
        scene.refused("old", offline),
        2,
        "as a tunnel that closed once"
    );
    let mut reads = 2;
    for wait in [30, 60, 120, 240, 480, 600, 600, 600] {
        assert_eq!(scene.refused("old", offline), reads, "at once");
        scene.pass(wait - 1);
        assert_eq!(scene.refused("old", offline), reads, "before {wait} s");
        scene.pass(1);
        reads += 1;
        assert_eq!(scene.refused("old", offline), reads, "after {wait} s");
    }
}

#[test]
fn a_new_token_that_is_refused_too_ends_the_readings() {
    let scene = Scene::new();
    assert_eq!(scene.refused("old", saves_new), 1);
    for _ in 0..5 {
        assert_eq!(scene.refused("new", saves_new), 1);
        scene.pass(3600);
    }
}

#[test]
fn a_host_that_keeps_its_token_is_not_asked_again() {
    let scene = Scene::new();
    let keeps = |_: &Path| Ok(Read::HostKeepsToken("the store key does not open".into()));
    for _ in 0..5 {
        assert_eq!(scene.refused("old", keeps), 1);
        scene.pass(3600);
    }
    // The operator added the host again.
    scene.accepted();
    assert_eq!(scene.refused("old", keeps), 2);
}

#[test]
fn a_host_that_gives_the_same_token_is_asked_again_after_the_longest_wait() {
    let scene = Scene::new();
    let same = |_: &Path| Ok(Read::LongWait("still the same token".into()));
    assert_eq!(scene.refused("old", same), 1);
    scene.pass(599);
    assert_eq!(scene.refused("old", same), 1, "before 10 minutes");
    scene.pass(1);
    assert_eq!(scene.refused("old", same), 2, "it did not end");
    scene.pass(599);
    assert_eq!(scene.refused("old", same), 2, "the wait stays long");
    assert!(scene.renewals.reads_on(FORGE));
}

#[test]
fn the_readings_tell_if_they_go_on() {
    let scene = Scene::new();
    assert!(scene.renewals.reads_on(FORGE), "not asked yet");
    let keeps = |_: &Path| Ok(Read::HostKeepsToken("why".into()));
    scene.refused("old", keeps);
    assert!(!scene.renewals.reads_on(FORGE));
    scene.accepted();
    assert!(scene.renewals.reads_on(FORGE));
    scene.refused("old", offline);
    assert!(scene.renewals.reads_on(FORGE), "waiting for the next try");
}

#[test]
fn a_sign_in_that_failed_starts_at_the_longest_wait() {
    for kind in ["auth_refused", "host_key_changed", "host_key_unknown"] {
        let said = format!("{{\"event\":\"failed\",\"kind\":\"{kind}\",\"message\":\"why\"}}\n");
        assert_eq!(
            what_it_did(Some(1), &said).unwrap(),
            Read::LongWait("why".into()),
            "{kind}"
        );
    }
    let said =
        format!("{{\"event\":\"failed\",\"kind\":\"{TOKEN_UNCHANGED}\",\"message\":\"same\"}}\n");
    assert_eq!(
        what_it_did(Some(1), &said).unwrap(),
        Read::LongWait("same".into())
    );
}

#[test]
fn a_dial_with_the_token_before_reads_nothing() {
    let scene = Scene::new();
    assert_eq!(scene.refused("older", saves_new), 0);
    assert_eq!(scene.refused("old", saves_new), 1, "it cost no turn");
}

#[test]
fn a_host_that_accepts_in_turns_keeps_its_wait() {
    let scene = Scene::new();
    let same = |_: &Path| Ok(Read::Saved);
    for reads in [1, 2, 2, 2] {
        assert_eq!(scene.refused("old", same), reads);
        scene.accepted();
    }
    scene.pass(600);
    scene.accepted();
    assert_eq!(scene.refused("old", same), 3);
    scene.accepted();
    assert_eq!(scene.refused("old", same), 4, "the wait began again");
}

#[test]
fn one_reading_runs_at_a_time() {
    let scene = Scene::new();
    let reads = scene.refused("old", |_| {
        scene.pass(3600);
        assert!(!scene.renewals.takes_turn(FORGE, scene.now.get()));
        assert!(scene.renewals.takes_turn("another", scene.now.get()));
        scene.accepted();
        assert!(!scene.renewals.takes_turn(FORGE, scene.now.get()));
        Ok(Read::Saved)
    });
    assert_eq!(reads, 1);
}

#[test]
fn the_failed_line_says_if_asking_again_can_help() {
    let said = |kind: &str| {
        format!(
            "{{\"event\":\"note\",\"text\":\"a\"}}\n\
             {{\"event\":\"failed\",\"kind\":\"{kind}\",\"message\":\"why\"}}\nError: why\n"
        )
    };
    let keeps = what_it_did(Some(1), &said(HOST_KEEPS_TOKEN)).unwrap();
    assert_eq!(keeps, Read::HostKeepsToken("why".into()));
    let later = what_it_did(Some(1), &said("unreachable")).unwrap_err();
    assert_eq!(later.to_string(), "why");
    assert!(what_it_did(None, "").is_err());
    assert_eq!(what_it_did(Some(0), "").unwrap(), Read::Saved);
}
