//! What a run, `ralphy host add` and `ralphy host remove` do with the record, and the time
//! that a run takes.

use super::*;

pub(super) fn record_file(fleet: &Fleet) -> PathBuf {
    fleet.path().join("ssh").join("peer-key-replacement.json")
}

/// The files of the new key are gone, and a host has its line. The text of the error says
/// which file to delete and which command to run.
#[test]
fn the_advice_for_a_lost_new_key_works() {
    let fleet = Fleet::of(&["anvil", "forge"]);
    fleet.set_offline(&["anvil"]);
    fleet.run();
    let record = fleet.record();
    let new = replacement::new_key(fleet.path(), &record)
        .unwrap()
        .unwrap();
    std::fs::remove_file(&new.path).unwrap();
    fleet.set_offline(&[]);
    let why = fleet.try_run(Run::now(true)).unwrap_err().to_string();

    let (_, rest) = why.split_once("Delete the file ").expect("a file");
    let (file, rest) = rest.split_once(", then run `").expect("a command");
    assert!(rest.starts_with("ralphy host replace-key`"), "{why}");
    std::fs::remove_file(file).unwrap();
    fleet.run();
    assert_eq!(fleet.body_in_use(), "NEW2");
    assert_eq!(Replacement::read(fleet.path()).unwrap(), None);
    for name in ["anvil", "forge"] {
        let keys = fleet.keys(name);
        assert!(
            keys.contains(" NEW2 ") && !keys.contains(" BODY "),
            "{keys}"
        );
    }
}

#[test]
fn each_host_and_the_run_have_a_limit_of_time() {
    let fleet = Fleet::of(&["anvil", "forge"]);
    let ended = Run {
        only_continue: false,
        until: Instant::now(),
    };
    let said = fleet.try_run(ended).unwrap();
    assert!(said.contains("no time left"), "{said}");
    assert_eq!(fleet.body_in_use(), "BODY");
    assert!(fleet.hosts.borrow().limits.is_empty(), "no host was asked");

    fleet.set_offline(&["anvil"]);
    fleet.run();
    let after = Instant::now() + HOST_LIMIT;
    let limits = fleet.hosts.borrow().limits.clone();
    let [(_, anvil), (_, forge)] = limits.as_slice() else {
        panic!("one shell for each host: {limits:?}");
    };
    assert!(anvil < forge && *forge <= after, "each host has its own");
}

/// The record is damaged, or of a newer version.
#[test]
fn a_record_that_does_not_read_stops_an_add_and_not_a_removal() {
    for offline in [false, true] {
        let fleet = Fleet::of(&["anvil", "forge"]);
        std::fs::write(record_file(&fleet), "not JSON").unwrap();
        // Any command on a host ends this test.
        fleet.hosts.borrow_mut().left = Some(0);
        let why = fleet.try_add("forge").unwrap_err().to_string();
        assert!(why.contains("run `ralphy host replace-key`"), "{why}");

        fleet.hosts.borrow_mut().left = None;
        fleet.set_offline(if offline { &["forge"] } else { &[] });
        let removed = fleet.remove("forge");
        assert_eq!(removed.is_err(), offline, "{removed:?}");
        let keys = if offline {
            format!("{OPERATOR}{OLD}")
        } else {
            OPERATOR.to_owned()
        };
        assert_eq!(fleet.keys("forge"), keys);
        assert!(super::super::super::find_host(fleet.path(), "forge").is_err());
        let text = std::fs::read_to_string(record_file(&fleet)).unwrap();
        assert_eq!(text, "not JSON", "it stays as it is");
    }
}

/// Its line can be in another file there, and nothing else names it after the removal.
#[test]
fn a_removal_names_a_key_with_no_line() {
    let fleet = Fleet::of(&["anvil", "forge"]);
    fleet.set_offline(&["anvil", "forge"]);
    fleet.run();
    fleet.set_offline(&[]);
    let said = fleet.remove("forge").unwrap();
    let no_line = "The file .ssh/authorized_keys on forge has no line of another SSH key";
    assert!(said.contains(no_line), "{said}");
}
