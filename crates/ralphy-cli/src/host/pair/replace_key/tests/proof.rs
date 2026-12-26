//! What a run does with a host that had the line of the new key, before the old key goes.

use super::*;

const DAY: u64 = 24 * 60 * 60;

/// `forge` has the new line, and `anvil` was off.
fn with_one_host_left() -> Fleet {
    let fleet = Fleet::of(&["anvil", "forge"]);
    fleet.set_offline(&["anvil"]);
    fleet.run();
    fleet.set_offline(&[]);
    fleet
}

/// The last sign-in with the new key on `forge` was `days` days ago.
fn forge_was_proven(fleet: &Fleet, days: u64) {
    let file = record::record_file(fleet);
    let text = std::fs::read_to_string(&file).unwrap();
    let mut json: serde_json::Value = serde_json::from_str(&text).unwrap();
    let proven = &mut json["hosts"][HOST_ID]["proven"];
    let now = std::time::UNIX_EPOCH.elapsed().unwrap().as_secs();
    assert!(proven.as_u64().is_some_and(|at| now - at < 60), "{text}");
    *proven = (now - days * DAY).into();
    std::fs::write(file, json.to_string()).unwrap();
}

/// Somebody cleaned the keys file of `forge` while `anvil` was off. The two lines of Ralphy
/// have the same comment, so one of them can look like a copy.
#[test]
fn a_host_that_lost_a_line_does_not_lose_the_way_in() {
    for left in [OLD, NEW] {
        let fleet = with_one_host_left();
        *fleet.hosts.borrow_mut().keys("forge") = format!("{OPERATOR}{left}");
        let said = fleet.run();
        assert!(said.contains("is in use"), "{said}");
        fleet.assert_done(&["anvil", "forge"], left);
    }
}

#[test]
fn a_host_that_refuses_the_new_key_now_keeps_the_old_one_in_use() {
    let fleet = with_one_host_left();
    fleet.hosts.borrow_mut().refuses_new = Some("forge".to_owned());
    let said = fleet.run();
    assert!(said.contains("forge did not confirm"), "{said}");
    assert_eq!(fleet.body_in_use(), "BODY");
    assert_eq!(fleet.record().hosts[HOST_ID].proven, None);
}

/// `forge` does not answer when `anvil` is ready.
#[test]
fn an_old_proof_keeps_the_old_key_in_use() {
    for (days, in_use) in [(8, "BODY"), (6, "NEW1")] {
        let fleet = with_one_host_left();
        forge_was_proven(&fleet, days);
        fleet.set_offline(&["forge"]);
        let said = fleet.run();
        assert!(said.contains("forge did not confirm"), "{said}");
        assert_eq!(fleet.body_in_use(), in_use, "{days} days");

        let host = super::super::super::find_host(fleet.path(), "forge").unwrap();
        let left = replacement::hosts_left(fleet.path()).unwrap();
        assert_eq!(left.waiting, [host.name], "{days} days");
        fleet.set_offline(&[]);
        fleet.run();
        fleet.assert_done(&["anvil", "forge"], "both answered");
    }
}

/// The run ends while it works on the first host.
#[test]
fn a_run_starts_with_the_hosts_that_the_last_one_did_not_try() {
    let fleet = Fleet::of(&["anvil", "forge"]);
    // The two of the generator, and the first command on a host.
    fleet.hosts.borrow_mut().left = Some(2);
    let run = std::panic::AssertUnwindSafe(|| fleet.run());
    assert!(std::panic::catch_unwind(run).is_err());
    fleet.hosts.borrow_mut().left = None;
    fleet.run();
    let hosts = fleet.hosts.borrow();
    let tried: Vec<_> = hosts.limits.iter().map(|(dest, _)| dest.as_str()).collect();
    assert_eq!(tried.get(..3), Some(["anvil", "forge", "anvil"].as_slice()));
}
