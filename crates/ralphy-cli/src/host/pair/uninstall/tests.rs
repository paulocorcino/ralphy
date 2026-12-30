use super::super::tests::{json, linux_keys_host, paired_store};
use super::super::{find_host, remove, Also};
use super::*;
use crate::host::checks::tests::description;
use crate::host::consent::{ClosesConsoles, Consent};
use crate::host::ssh::tests::{out, FakeHost};

const UNKNOWN_FLAG: &str = "error: unexpected argument '--for-host-remove' found\n";

/// A Linux host with `consoles` open and `runs` at work, whose Ralphy goes with the uninstall.
fn host_with(consoles: usize, runs: usize) -> FakeHost {
    let mut d = description("linux");
    d.open_consoles = Some(consoles);
    let facts = Checklist {
        runs: Some(runs),
        ..Checklist::default()
    };
    let facts = serde_json::to_string(&facts).expect("the facts");
    FakeHost::before_doctor()
        .answer("daemon describe", out(0, &json(&d), ""))
        .answer("update --checklist", out(0, &facts, ""))
        .answer("uninstall --for-host-remove", out(0, "", ""))
        .answer("--version", out(127, "", "sh: ralphy: not found\n"))
}

/// `host`, then the answers that every removal reads.
fn signed_in(mut host: FakeHost) -> FakeHost {
    host.answers.append(&mut linux_keys_host().answers);
    host
}

/// Removes the host and uninstalls Ralphy; whether the host is still in the list, and the text.
fn run(fake: &mut FakeHost, agreed: bool) -> (Result<()>, bool, String) {
    let (store, host) = paired_store();
    let consent = Consent::of(agreed, true);
    let mut report = Report::text(Vec::new()).with_consent(consent);
    let done = remove(fake, store.path(), &host, Also::Uninstall, &mut report);
    let kept = find_host(store.path(), "svrapp").is_ok();
    let printed = String::from_utf8(report.into_inner()).expect("text");
    (done, kept, printed)
}

#[test]
fn the_host_uninstalls_first_and_its_access_goes_last() {
    let mut fake = signed_in(host_with(0, 0));
    let (done, kept, printed) = run(&mut fake, true);
    done.expect("removed");
    let sent = |needle| fake.index_of(needle).expect("the command was sent");
    let steps = [
        sent("update --checklist"),
        sent("uninstall --for-host-remove"),
        sent("--version"),
        sent("cat >"),
    ];
    assert!(steps.is_sorted(), "{:?}", fake.commands());
    assert!(!fake.commands().iter().any(|c| c.contains("--purge")));
    assert!(!kept, "the host left the list");
    assert!(
        printed.contains("Uninstalled Ralphy from svrapp"),
        "{printed}"
    );
}

#[test]
fn nothing_changes_before_the_operator_agrees() {
    let mut fake = signed_in(host_with(3, 1));
    let (done, kept, _) = run(&mut fake, false);
    let asked = done.expect_err("it asks");
    assert!(asked.is::<ClosesConsoles>(), "{asked:#}");
    assert!(kept);
    for change in ["uninstall", "cat >"] {
        assert!(fake.index_of(change).is_none(), "{:?}", fake.commands());
    }
}

#[test]
fn a_failed_uninstall_keeps_the_host_and_its_access() {
    let refused = out(1, "", "Error: removing the daemon autostart: denied\n");
    let failed = FakeHost::before_doctor().answer("uninstall --for-host-remove", refused);
    let stays = FakeHost::before_doctor().answer("--version", out(0, "ralphy 1\n", ""));
    for (mut fake, why) in [(failed, "autostart: denied"), (stays, "still answers")] {
        fake.answers.append(&mut host_with(0, 0).answers);
        let mut fake = signed_in(fake);
        let (done, kept, _) = run(&mut fake, true);
        let why_not = format!("{:#}", done.expect_err("it failed"));
        assert!(why_not.contains(why), "{why_not}");
        assert!(
            why_not.contains("svrapp is still in your list"),
            "{why_not}"
        );
        assert!(kept && fake.index_of("cat >").is_none(), "{why}");
    }
}

#[test]
fn a_second_try_only_removes_the_access() {
    let gone = out(127, "", "sh: ralphy: not found\n");
    let mut fake = signed_in(FakeHost::before_doctor().answer("daemon describe", gone));
    let (done, kept, _) = run(&mut fake, false);
    done.expect("nothing to agree to");
    assert!(!kept && fake.index_of("cat >").is_some());
    assert!(fake.index_of("uninstall").is_none());
}

#[test]
fn an_older_ralphy_is_uninstalled_too_and_the_operator_reads_what_can_start() {
    let mut fake = FakeHost::before_doctor()
        .answer("uninstall --for-host-remove", out(2, "", UNKNOWN_FLAG))
        .answer(
            "ralphy uninstall",
            out(0, "", "warning: could not remove the entry\n"),
        );
    fake.answers.append(&mut host_with(0, 0).answers);
    let (done, kept, printed) = run(&mut signed_in(fake), true);
    done.expect("removed");
    assert!(!kept);
    assert!(printed.contains("could not remove the entry"), "{printed}");
    assert!(printed.contains("can start by themselves"), "{printed}");
}

#[test]
fn a_silent_host_stays_in_the_list() {
    let silent = out(
        255,
        "",
        "ssh: connect to host svrapp port 22: Connection timed out\r\n",
    );
    let mut fake = FakeHost::before_doctor().answer("uname -s", silent);
    let (done, kept, _) = run(&mut fake, true);
    let why = done.expect_err("no answer").to_string();
    assert!(kept && why.contains("was not uninstalled"), "{why}");
}

#[test]
fn the_other_computers_are_the_ones_with_a_key_line_of_ralphy() {
    let keys = "ssh-ed25519 OTHER me@laptop\n\
                restrict ssh-ed25519 BODY ralphy-peer@anvil\n\
                ssh-ed25519 BODY2 ralphy-peer@forge\n\
                ssh-ed25519 BODY3 ralphy-peer@forge\n\
                # ssh-ed25519 BODY4 ralphy-peer@old\n";
    let mut fake = FakeHost::before_doctor().answer("cat .ssh/authorized_keys", out(0, keys, ""));
    let mut s = Session {
        shell: &mut fake,
        dest: "svrapp",
        identity: None,
        os: HostOs::Linux,
    };
    let names = other_computers(&mut s, &["BODY"]).expect("read");
    assert_eq!(names, ["forge"]);
}

#[test]
fn the_question_says_what_closes_and_who_loses_access() {
    let ask = |os, consoles, runs, others: &[&str]| {
        let others: Vec<String> = others.iter().map(|o| (*o).to_owned()).collect();
        question("lab", os, Work { consoles, runs }, &others)
    };
    let linux = HostOs::Linux;
    let cases = [
        (ask(linux, Consoles::None, Some(0), &[]), None),
        (
            ask(linux, Consoles::Open(3), Some(1), &[]),
            Some("3 consoles and 1 run will close"),
        ),
        (
            ask(linux, Consoles::None, Some(2), &["forge"]),
            Some("2 runs will close. forge can also use Ralphy on lab. It will lose access"),
        ),
        (
            ask(linux, Consoles::NotKnown, None, &[]),
            Some("All consoles on lab will close. Ralphy does not know if a run works on lab now"),
        ),
    ];
    for (said, want) in cases {
        assert_eq!(said.as_deref(), want);
    }
    let windows = ask(HostOs::Windows, Consoles::None, Some(0), &[]).expect("it says WSL");
    assert!(windows.contains("Ralphy in WSL"), "{windows}");
}
