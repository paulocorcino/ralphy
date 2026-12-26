use ralphy_daemon::peer::key::{current_key_path, ensure_peer_key};
use ralphy_daemon::peer::{HOST_KEEPS_TOKEN, TOKEN_UNCHANGED};

use super::super::find_host_by_id;
use super::super::tests::{write_key, HOST_ID};
use super::*;
use crate::host::checks::tests::description;
use crate::host::ssh::tests::{out, FakeHost};
use ralphy_daemon::peer::key::PeerKey;

const OLD: &str = "the-old-token";
const NEW: &str = "the-new-token";
const ANOTHER_ID: &str = "01ARZ3NDEKTSV4RRFFQ69G5FA0";

/// The flow takes its shell, and the test reads the calls after it.
impl HostShell for &mut FakeHost {
    fn run(&mut self, identity: Option<&Path>, command: &str, stdin: &[u8]) -> Result<HostOutput> {
        (**self).run(identity, command, stdin)
    }

    fn run_with_key(&mut self, key: &PeerKey, command: &str) -> Result<HostOutput> {
        (**self).run_with_key(key, command)
    }

    fn accepts(&mut self, public_line: &str) -> Result<bool> {
        (**self).accepts(public_line)
    }

    fn has_password(&self) -> bool {
        (**self).has_password()
    }

    fn run_with_password(&mut self, command: &str, stdin: &[u8]) -> Result<HostOutput> {
        (**self).run_with_password(command, stdin)
    }

    fn set_options(&mut self, options: Vec<String>) {
        (**self).set_options(options);
    }

    fn knock(&mut self, options: &[String]) -> Result<HostOutput> {
        (**self).knock(options)
    }

    fn resolve(&mut self) -> Result<(String, u16)> {
        (**self).resolve()
    }
}

/// A store that knows the host `svrapp`, which the peer key signs in to.
fn paired_store() -> (tempfile::TempDir, PeerDescriptor) {
    let store = tempfile::tempdir().unwrap();
    ensure_peer_key(store.path(), |key| write_key(key, "BODY")).unwrap();
    let mut d = description("linux");
    d.token = Some(OLD.to_owned());
    let mut host = peer::paired_descriptor(&d, "svrapp", 7402, None).unwrap();
    host.tunnel.as_mut().unwrap().uses_peer_key = true;
    peer::write_descriptor(store.path(), &host).unwrap();
    (store, host)
}

/// The answer of the describe step, with a banner before it.
fn described(id: &str, token: Option<&str>) -> HostOutput {
    described_as(Some(id), token)
}

fn described_as(id: Option<&str>, token: Option<&str>) -> HostOutput {
    let mut d = description("linux");
    d.daemon_id = id.map(str::to_owned);
    // Nothing but the token may come from the host.
    d.name = Some("renamed".to_owned());
    d.port = 9999;
    d.token = token.map(str::to_owned);
    let json = serde_json::to_string(&d).unwrap();
    out(0, &format!("Welcome\n{json}\n"), "")
}

/// Runs the flow against a host that gives `answer`, after `meanwhile`: the result, what it
/// printed as JSON, and the key files it signed in with.
fn run(
    store: &Path,
    host: &PeerDescriptor,
    answer: &HostOutput,
    meanwhile: impl Fn(),
) -> (Result<()>, String, Vec<Option<std::path::PathBuf>>) {
    let mut report = Report::json(Vec::new());
    let mut fake = FakeHost::before_doctor()
        .answer("uname -s", out(0, "Linux\n", ""))
        .answer("describe --with-token", answer.clone());
    let mut once = Some(&mut fake);
    let done = refresh_token(
        store,
        host,
        |dest| {
            assert_eq!(dest, "svrapp");
            meanwhile();
            once.take().context("a second shell")
        },
        &mut report,
    );
    if let Err(e) = &done {
        report.failed(e).unwrap();
    }
    let printed = String::from_utf8(report.into_inner()).unwrap();
    let keys = fake.calls.iter().map(|call| call.0.clone()).collect();
    (done, printed, keys)
}

/// `ssh` failed, or the host said something: the store keeps its peer as it was.
fn assert_nothing_saved(answer: &HostOutput, kind: &str, says: &str) {
    let (store, host) = paired_store();
    let (done, printed, _) = run(store.path(), &host, answer, || {});
    let why = format!("{:#}", done.unwrap_err());
    assert!(why.contains(says), "{why}");
    assert!(
        printed.contains(&format!(r#""kind":"{kind}""#)),
        "{printed}"
    );
    assert!(!printed.contains(NEW) && !why.contains(NEW), "{printed}");
    assert_eq!(peer::known_in(&store.path().join("peers")), [host]);
}

#[test]
fn a_refused_token_is_read_again_over_ssh() {
    let (store, mut host) = paired_store();
    let file = store.path().join("peers").join(format!("{HOST_ID}.toml"));
    let before = std::fs::read_to_string(&file).unwrap();
    let (done, printed, keys) = run(store.path(), &host, &described(HOST_ID, Some(NEW)), || {});
    done.unwrap();
    assert!(printed.contains("Saved the new access token"), "{printed}");
    assert!(!printed.contains(NEW), "{printed}");
    let key = current_key_path(store.path()).unwrap();
    assert_eq!(keys, [key.clone(), key]);
    assert_eq!(std::fs::read_to_string(&file).unwrap(), before);
    host.token = NEW.to_owned();
    assert_eq!(peer::known_in(&store.path().join("peers")), [host]);
}

#[test]
fn another_daemon_id_gives_no_token() {
    let answer = described(ANOTHER_ID, Some(NEW));
    assert_nothing_saved(&answer, HOST_KEEPS_TOKEN, "another daemon answers");
}

#[test]
fn an_answer_with_no_daemon_id_gives_no_token() {
    let answer = described_as(None, Some(NEW));
    assert_nothing_saved(&answer, HOST_KEEPS_TOKEN, "another daemon answers");
}

#[test]
fn a_host_whose_store_does_not_open_is_not_asked_again() {
    let closed = "Error: the daemon token cannot be used: the system does not open the store key";
    assert_nothing_saved(&out(1, "", closed), HOST_KEEPS_TOKEN, closed);
}

#[test]
fn the_token_that_is_refused_already_is_not_a_new_one() {
    let answer = described(HOST_ID, Some(OLD));
    assert_nothing_saved(&answer, TOKEN_UNCHANGED, "still has the access token");
}

/// These can be over at the next try.
#[test]
fn a_host_that_does_not_answer_is_asked_later() {
    let timed_out = "ssh: connect to host svrapp port 22: Connection timed out";
    assert_nothing_saved(&out(255, "", timed_out), "unreachable", "timed out");
    assert_nothing_saved(&out(127, "", "ralphy: not found"), "other", "no Ralphy");
}

#[test]
fn a_token_that_is_no_header_value_is_not_saved() {
    let answer = described(HOST_ID, Some("a\r\nb"));
    assert_nothing_saved(&answer, "other", "not valid");
}

#[test]
fn a_host_is_found_by_its_daemon_id_only() {
    let (store, host) = paired_store();
    let mut liar = host.clone();
    liar.daemon_id = ANOTHER_ID.to_owned();
    liar.name = HOST_ID.to_owned();
    peer::write_descriptor(store.path(), &liar).unwrap();
    assert_eq!(find_host_by_id(store.path(), HOST_ID).unwrap(), host);
    assert!(
        find_host_by_id(store.path(), "svrapp").is_err(),
        "a name is no key"
    );
}

#[test]
fn a_token_of_more_than_512_bytes_is_not_saved() {
    let longest = "a".repeat(512);
    let (store, host) = paired_store();
    let (done, _, _) = run(
        store.path(),
        &host,
        &described(HOST_ID, Some(&longest)),
        || {},
    );
    done.unwrap();
    let too_long = "a".repeat(513);
    let (store, host) = paired_store();
    let (done, _, _) = run(
        store.path(),
        &host,
        &described(HOST_ID, Some(&too_long)),
        || {},
    );
    assert!(done.unwrap_err().to_string().contains("not valid"));
    assert_eq!(peer::known_in(&store.path().join("peers")), [host]);
}

#[test]
fn a_host_that_changed_meanwhile_saves_nothing() {
    let answer = described(HOST_ID, Some(NEW));
    let (store, host) = paired_store();
    let remove = || peer::remove_descriptor(store.path(), HOST_ID).unwrap();
    let (done, printed, _) = run(store.path(), &host, &answer, remove);
    assert!(done.is_err(), "{printed}");
    let left = std::fs::read_dir(store.path().join("peers")).unwrap();
    assert_eq!(left.count(), 0, "a removed host stays removed");

    let mut edited = host.clone();
    edited.name = "renamed here".to_owned();
    let mut added_again = host.clone();
    added_again.token = "a third token".to_owned();
    let mut moved = host.clone();
    moved.tunnel.as_mut().unwrap().destination = "elsewhere".to_owned();
    for changed in [edited, added_again, moved] {
        let write = || drop(peer::write_descriptor(store.path(), &changed).unwrap());
        let (done, _, _) = run(store.path(), &host, &answer, write);
        assert!(done.unwrap_err().to_string().contains("meanwhile"));
        assert_eq!(peer::known_in(&store.path().join("peers")), [changed]);
    }
}
