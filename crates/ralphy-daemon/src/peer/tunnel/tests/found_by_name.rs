//! A host saved at a private address is tried at `<name>.local` too.

use super::*;
use crate::peer::client::{with_lost, PeerStatus};
use Attempt::{ByName, Saved};

fn found_spec() -> TunnelSpec {
    TunnelSpec {
        destination: "paulo@192.168.1.20".into(),
        local_name: Some("mac-mini".into()),
        ..spec(None)
    }
}

/// Ensure "mac" at `now` with `spawn`, and return the attempt it started.
fn started(
    tunnels: &Tunnels,
    spec: &TunnelSpec,
    now: Instant,
    spawn: fn(Attempt) -> Result<Child>,
) -> Attempt {
    let mut seen = None;
    let ensured = tunnels
        .ensure_with("mac", spec, (now, false), |attempt| {
            seen = Some(attempt);
            spawn(attempt)
        })
        .unwrap();
    assert_eq!(ensured, Ensured::Started);
    seen.expect("a started ensure spawned")
}

/// Ensure "mac" with an `ssh` that exits at once, wait for the exit, and
/// return the attempt it ran.
fn failed(tunnels: &Tunnels, spec: &TunnelSpec, now: Instant) -> Attempt {
    let attempt = started(tunnels, spec, now, exits_at_once);
    wait_exited(tunnels, "mac");
    attempt
}

#[test]
fn the_other_address_starts_at_once_and_the_pair_counts_as_one_exit() {
    let tunnels = Tunnels::new();
    let spec = found_spec();
    let now = Instant::now();
    let mut tried = vec![failed(&tunnels, &spec, now)];
    assert_eq!(tunnels.lost("mac"), None, "half a pair says nothing yet");
    tried.extend((0..3).map(|_| failed(&tunnels, &spec, now)));
    assert_eq!(tried, [Saved, ByName, Saved, ByName]);
    assert_eq!(tunnels.lost("mac"), Some(Lost::NoAnswer));
    assert_eq!(
        tunnels
            .ensure_with("mac", &spec, (now, false), |_| panic!("it waits"))
            .unwrap(),
        waiting(30),
        "two pairs are two exits"
    );
    tunnels.answered("mac", Instant::now());
    assert_eq!(tunnels.lost("mac"), None, "an answer clears why it failed");
}

/// Stop the held `ssh` of "mac", as a dropped connection would.
fn drop_connection(tunnels: &Tunnels) {
    let mut state = tunnels.lock();
    let held = state.held.get_mut("mac").unwrap();
    held.child.kill().unwrap();
    held.child.wait().unwrap();
}

#[test]
fn the_address_that_answered_is_tried_first_until_an_edit() {
    let tunnels = Tunnels::new();
    let spec = found_spec();
    let now = Instant::now();
    assert_eq!(failed(&tunnels, &spec, now), Saved);
    assert_eq!(started(&tunnels, &spec, now, stand_in), ByName);
    assert_eq!(tunnels.address_in_use("mac", &spec), None, "no answer yet");
    tunnels.answered("mac", Instant::now());
    assert_eq!(
        tunnels.address_in_use("mac", &spec).as_deref(),
        Some("mac-mini.local")
    );
    drop_connection(&tunnels);
    assert_eq!(started(&tunnels, &spec, now, stand_in), ByName);
    let edited = TunnelSpec {
        destination: "paulo@192.168.1.21".into(),
        ..spec
    };
    assert_eq!(started(&tunnels, &edited, now, stand_in), Saved);
    assert_eq!(tunnels.address_in_use("mac", &edited), None);
    drop_connection(&tunnels);
}

/// The `ssh` that served a dial exited, and the next one started before the
/// answer was read: the address of the new one is not the one that answered.
#[test]
fn an_answer_to_a_dial_older_than_the_held_ssh_is_not_its_address() {
    let tunnels = Tunnels::new();
    let spec = found_spec();
    let now = Instant::now();
    let dialled_at = now.checked_sub(Duration::from_secs(1)).unwrap();
    assert_eq!(failed(&tunnels, &spec, now), Saved);
    assert_eq!(started(&tunnels, &spec, now, stand_in), ByName);
    tunnels.answered("mac", dialled_at);
    assert_eq!(tunnels.address_in_use("mac", &spec), None);
    drop_connection(&tunnels);
}

#[test]
fn a_failed_pair_says_whether_another_computer_answered() {
    let spec = found_spec();
    let refused = Some("Host key verification failed.");
    let timed_out = Some("ssh: connect to host 192.168.1.20 port 22: Connection timed out");
    assert_eq!(
        found::verdict(&spec, [(Saved, timed_out), (ByName, None)]),
        Lost::NoAnswer
    );
    let other = |address: &str| Lost::OtherComputer {
        address: address.to_owned(),
    };
    assert_eq!(
        found::verdict(&spec, [(Saved, refused), (ByName, timed_out)]),
        other("192.168.1.20")
    );
    assert_eq!(
        found::verdict(&spec, [(Saved, timed_out), (ByName, refused)]),
        other("mac-mini.local")
    );
}

#[test]
fn the_diagnosis_of_a_failed_pair_names_its_cause() {
    let closed = |retry_in| PeerStatus::TunnelClosed {
        host: "mac".into(),
        cause: None,
        said: None,
        retry_in,
    };
    let none = with_lost(closed(Some(Duration::from_secs(30))), Some(Lost::NoAnswer));
    assert_eq!(none.state(), "tunnel-closed");
    assert_eq!(
        none.diagnosis("macOS"),
        "mac is not reachable at its saved address or by its name. If its address changed, \
         use Edit. Ralphy tries again in 30 seconds."
    );
    let other = Lost::OtherComputer {
        address: "192.168.1.20".into(),
    };
    let d = with_lost(closed(None), Some(other)).diagnosis("macOS");
    assert!(
        d.starts_with("The computer that answered at 192.168.1.20 is not mac,")
            && d.contains("Ralphy did not connect."),
        "got: {d}"
    );
    assert_eq!(with_lost(closed(None), None), closed(None));
}
