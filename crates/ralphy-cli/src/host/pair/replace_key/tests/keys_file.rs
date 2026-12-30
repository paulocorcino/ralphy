//! What a run does with a keys file that is not as it expects.

use super::*;
use crate::host::shell::HostOs;

fn their_line(n: usize) -> String {
    format!("ssh-ed25519 THEIRS{n} them\n")
}

/// The new key is in use, and the old line is still on `forge`, which did not answer.
fn with_an_old_line_left() -> Fleet {
    let fleet = Fleet::of(&["anvil", "forge"]);
    fleet.set_offline(&["anvil"]);
    fleet.run();
    fleet.set_offline(&["forge"]);
    fleet.run();
    fleet.set_offline(&[]);
    assert_eq!(fleet.body_in_use(), "NEW1");
    fleet
}

/// Another person adds a line each time after Ralphy read the file.
#[test]
fn a_keys_file_that_changes_is_read_again() {
    let fleet = with_an_old_line_left();
    fleet.hosts.borrow_mut().theirs = (0..5).map(their_line).collect();
    let said = fleet.run();
    assert!(said.contains("was not the text that Ralphy read"), "{said}");
    let theirs = |lines: &[usize]| -> String { lines.iter().copied().map(their_line).collect() };
    let after = format!("{OPERATOR}{OLD}{NEW}{}", theirs(&[4, 3, 2]));
    assert_eq!(fleet.keys("forge"), after, "three tries");
    assert!(!fleet.record().hosts[HOST_ID].old_line_removed);

    // The last two: the third time, the file stays.
    fleet.run();
    let after = format!("{OPERATOR}{NEW}{}", theirs(&[4, 3, 2, 1, 0]));
    assert_eq!(fleet.keys("forge"), after);
    assert_eq!(Replacement::read(fleet.path()).unwrap(), None);
}

/// `sshd` reads the old line from another file.
#[test]
fn a_host_with_no_old_line_to_see_is_not_changed() {
    let fleet = Fleet::of(&["forge"]);
    OPERATOR.clone_into(fleet.hosts.borrow_mut().keys("forge"));
    fleet.hosts.borrow_mut().other_file = vec!["BODY".to_owned()];
    let said = fleet.run();
    assert!(
        said.contains("not in the file .ssh/authorized_keys on forge"),
        "{said}"
    );
    assert_eq!(fleet.keys("forge"), OPERATOR);
    assert_eq!(fleet.body_in_use(), "BODY");
}

#[test]
fn a_missing_line_counts_once_the_host_refuses_the_key() {
    let fleet = with_an_old_line_left();
    let without = format!("{OPERATOR}{NEW}");
    without.clone_into(fleet.hosts.borrow_mut().keys("forge"));
    fleet.hosts.borrow_mut().other_file = vec!["BODY".to_owned()];
    let said = fleet.run();
    assert!(said.contains("still accepts the old SSH key"), "{said}");
    assert!(!fleet.record().hosts[HOST_ID].old_line_removed);

    fleet.hosts.borrow_mut().other_file.clear();
    fleet.run();
    fleet.assert_done(&["anvil", "forge"], "the host refuses the old key");
}

#[test]
fn a_keys_file_that_is_not_utf_8_is_not_changed() {
    let fleet = with_an_old_line_left();
    let latin = "command=\"/home/jos\u{fffd}/x\" ssh-ed25519 THEIRS them\n";
    fleet.hosts.borrow_mut().keys("forge").push_str(latin);
    let before = fleet.keys("forge");
    let said = fleet.run();
    assert!(said.contains("not UTF-8"), "{said}");
    assert_eq!(fleet.keys("forge"), before);
}

/// The write failed for another reason: the text is the one that Ralphy read.
#[test]
fn a_write_that_fails_is_not_tried_again() {
    let fleet = with_an_old_line_left();
    let before = fleet.keys("forge");
    fleet.hosts.borrow_mut().write_fails = Some((1, before.clone()));
    let said = fleet.run();
    assert!(said.contains("could not remove a line"), "{said}");
    assert!(
        said.contains(FAILED_WRITE.trim()),
        "what the host said: {said}"
    );
    assert_eq!(fleet.keys("forge"), before);
    assert_eq!(fleet.record().hosts[HOST_ID].damaged, None);
}

/// The disk was full in the middle of the write. The text that is left has no old line, and
/// the host refuses the old key.
#[test]
fn a_damaged_keys_file_stays_in_the_record() {
    let cut = OPERATOR.split_at(20).0;
    let whole = format!("{OPERATOR}{NEW}");
    for added_again in [false, true] {
        let fleet = with_an_old_line_left();
        fleet.hosts.borrow_mut().write_fails = Some((4, format!("{NEW}{cut}")));
        fleet.run();
        fleet.hosts.borrow_mut().write_fails = None;
        let said = fleet.run();
        assert!(said.contains("can be damaged"), "{said}");
        let left = replacement::hosts_left(fleet.path()).unwrap();
        let copy = ("forge".to_owned(), "/home/me/.ssh/good".to_owned());
        assert_eq!((left.damaged, left.waiting), (vec![copy], Vec::new()));

        // Somebody corrects the file. With another text, only they know that it is whole.
        whole.clone_into(fleet.hosts.borrow_mut().keys("forge"));
        if added_again {
            fleet
                .hosts
                .borrow_mut()
                .keys("forge")
                .push_str(&their_line(1));
            fleet.run();
            assert!(fleet.record().hosts[HOST_ID].damaged.is_some());
            fleet.add("forge");
        } else {
            fleet.run();
        }
        assert_eq!(Replacement::read(fleet.path()).unwrap(), None);
    }
}

/// The keys file of a Windows administrator is another one.
#[test]
fn a_windows_administrator_gets_the_line_in_the_shared_file() {
    let fleet = Fleet::of(&["forge"]);
    let record = replacement::begin(fleet.path()).unwrap().unwrap();
    replacement::make_new_key(fleet.path(), |key| fleet.generate(key)).unwrap();
    let new = replacement::new_key(fleet.path(), &record)
        .unwrap()
        .unwrap();
    let mut host = FakeHost::default()
        .answer(
            "--- groups",
            out(0, "BUILTIN\\Administrators S-1-5-32-544", ""),
        )
        .answer("if exist", out(0, &OLD.replace('\n', "\r\n"), ""))
        .answer("OpenOrCreate", out(0, "", ""))
        .answer("uname -s", out(1, "", "'uname' is not recognized"))
        .answer(
            "cmd.exe /c ver",
            out(0, "Microsoft Windows [Version 10.0.26200]", ""),
        );
    let mut session = Session {
        shell: &mut host,
        dest: "forge",
        identity: None,
        os: HostOs::Windows,
    };
    add_new_line(&mut session, fleet.path(), &new).unwrap();
    let shared = r"C:\ProgramData\ssh\administrators_authorized_keys";
    for (what, input) in [("if exist", ""), ("OpenOrCreate", NEW)] {
        let (_, command, stdin) = &host.calls[host.index_of(what).unwrap()];
        assert!(command.contains(shared), "{command}");
        assert_eq!(stdin, input.as_bytes());
    }
}
