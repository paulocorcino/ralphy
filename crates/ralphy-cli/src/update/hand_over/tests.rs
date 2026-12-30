use std::cell::{Cell, RefCell};

use super::*;

/// The steps that ran while `fails` failed, and the end of the hand-over.
fn run_with(fails: &[&str]) -> (Vec<&'static str>, Result<()>) {
    let ran = RefCell::new(Vec::new());
    let step = |name: &'static str| {
        ran.borrow_mut().push(name);
        if fails.contains(&name) {
            bail!("no {name}");
        }
        Ok(())
    };
    let steps = Steps {
        stop_old: &|| step("stop old"),
        start_new: &|| step("start new"),
        stop_new: &|| step("stop new"),
        restore: &|| step("restore"),
        run_old: &|| step("run old"),
        restore_entry: &|| step("restore entry"),
    };
    let end = hand_over(&steps, &mut |_| {});
    (ran.into_inner(), end)
}

/// Each row: what fails, the steps that run, and the end of what the operator reads.
#[test]
fn a_failed_update_starts_the_old_daemon_whatever_else_fails() {
    let to_new = ["stop old", "start new"];
    let back = ["restore", "run old", "restore entry"];
    let after_new = [&to_new[..], &["stop new"], &back].concat();
    let new = "the new version did not start";
    let again = "The old version is running again";
    let no_start = format!("{new}. {again}. Reason: no start new");
    let rows: [(&[&str], Vec<&str>, String); 6] = [
        (&["start new"], after_new.clone(), no_start.clone()),
        (&["start new", "stop new"], after_new.clone(), no_start),
        (
            &["start new", "restore"],
            after_new.clone(),
            format!(
                "{new}. {again}. The old program file is not back. \
                 Reason: no start new; no restore"
            ),
        ),
        (
            &["start new", "restore entry"],
            after_new.clone(),
            format!(
                "{new}. {again}. It does not start by itself after a restart. \
                 Reason: no start new; no restore entry"
            ),
        ),
        (
            &["start new", "run old"],
            after_new,
            format!("{new}. The old version did not start again. Reason: no start new; no run old"),
        ),
        (
            &["stop old"],
            [&["stop old"][..], &back].concat(),
            format!("the old version did not stop. {again}. Reason: no stop old"),
        ),
    ];
    for (fails, steps, end) in rows {
        let (ran, result) = run_with(fails);
        assert_eq!(ran, steps, "{fails:?}");
        let why = result
            .expect_err("the new version does not run")
            .to_string();
        assert_eq!(why, end, "{fails:?}");
    }
    let (ran, end) = run_with(&[]);
    assert_eq!(ran, to_new);
    end.expect("a healthy daemon stays");
}

#[test]
fn a_daemon_is_healthy_only_when_it_answers_as_the_wanted_version() {
    let long = Duration::from_secs(30);
    let answers = |version: &str| Some(version.to_owned());
    let asked = Cell::new(0);
    // The old daemon can answer while it stops.
    let old_then_new = || {
        asked.set(asked.get() + 1);
        answers(if asked.get() < 3 { "v1" } else { "v2" })
    };
    healthy_within(long, &|| false, &old_then_new, Some("v2")).expect("v2 answered");
    assert_eq!(asked.get(), 3);
    healthy_within(long, &|| false, &|| answers("v1"), None).expect("any version");

    let refused = |ended: bool, version: Option<String>| {
        let end = healthy_within(Duration::ZERO, &|| ended, &|| version.clone(), Some("v2"));
        end.expect_err("not healthy").to_string()
    };
    assert!(refused(true, answers("v2")).contains("daemon.log"));
    assert!(refused(false, answers("v1")).contains("did not answer"));
    assert!(refused(false, None).contains("did not answer"));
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

#[test]
#[expect(
    clippy::disallowed_methods,
    reason = "nextest runs each test in its own process, so a test may change its environment"
)]
fn a_second_update_does_not_touch_the_binary_or_the_record_of_the_first() {
    let root = tempfile::tempdir().expect("a folder");
    let store = root.path().join("store");
    std::env::set_var("RALPHY_DAEMON_DIR", &store);
    let dest = root.path().join("ralphy");
    std::fs::write(&dest, "old").expect("the old binary");
    let first = update_record::own_update(&store).expect("the first update");
    let refused = run(&dest, None, Channel::Stable).expect_err("one at a time");
    assert!(refused.to_string().contains("another update"), "{refused}");
    assert_eq!(std::fs::read_to_string(&dest).expect("a binary"), "old");
    assert_eq!(update_record::read_in(&store).expect("no record"), None);
    drop(first);
}
