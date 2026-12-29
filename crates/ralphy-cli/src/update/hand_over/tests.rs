use std::cell::RefCell;

use super::*;

/// Which step fails.
#[derive(Clone, Copy, PartialEq)]
enum Fails {
    Nothing,
    StopOld,
    StartNew,
}

/// The steps that ran, and the end of the hand-over.
fn run_with(fails: Fails) -> (Vec<&'static str>, Result<()>) {
    let ran = RefCell::new(Vec::new());
    let step = |name: &'static str, fail: Fails| {
        ran.borrow_mut().push(name);
        if fail != Fails::Nothing && fails == fail {
            bail!("no {name}");
        }
        Ok(())
    };
    let steps = Steps {
        stop_old: &|| step("stop old", Fails::StopOld),
        start_new: &|| step("start new", Fails::StartNew),
        stop_new: &|| step("stop new", Fails::Nothing),
        restore: &|| step("restore", Fails::Nothing),
        start_old: &|| step("start old", Fails::Nothing),
    };
    let end = hand_over(&steps, &mut |_| {});
    (ran.into_inner(), end)
}

#[test]
fn a_new_daemon_that_is_not_healthy_gives_the_old_one_back() {
    let (ran, end) = run_with(Fails::StartNew);
    let back = ["stop old", "start new", "stop new", "restore", "start old"];
    assert_eq!(ran, back);
    let why = end.expect_err("the new version does not run").to_string();
    assert!(why.ends_with("the previous version runs again"), "{why}");
    let (ran, end) = run_with(Fails::Nothing);
    assert_eq!(ran, ["stop old", "start new"]);
    end.expect("a healthy daemon stays");
}

#[test]
fn an_old_daemon_that_does_not_stop_keeps_its_binary() {
    let (ran, end) = run_with(Fails::StopOld);
    assert_eq!(ran, ["stop old", "restore"], "two daemons must not run");
    end.expect_err("the new version does not run");
}

#[test]
fn a_restore_puts_the_old_binary_back_or_leaves_no_binary() {
    let folder = tempfile::tempdir().expect("a folder");
    let (dest, parked) = (
        folder.path().join("ralphy"),
        folder.path().join("ralphy.old"),
    );
    std::fs::write(&dest, "new").expect("the new binary");
    std::fs::write(&parked, "old").expect("the old binary");
    restore(&dest, Some(&parked)).expect("the old binary is back");
    assert_eq!(std::fs::read_to_string(&dest).expect("a binary"), "old");
    // The old daemon ran from another folder: there was no binary here.
    restore(&dest, None).expect("the new binary is gone");
    assert!(!dest.exists());
}
