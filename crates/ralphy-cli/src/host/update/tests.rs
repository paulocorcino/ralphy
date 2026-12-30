use ralphy_daemon::peer::PEER_PROTOCOL_VERSION;
use sha2::{Digest, Sha256};

use super::*;
use crate::host::checks::tests::description;
use crate::host::consent::Consent;
use crate::host::install::Source;
use crate::host::pair::tests::{local, paired_by_name, LINUX_PROBE};
use crate::host::ssh::tests::{out, FakeHost};
use crate::host::ssh::HostOutput;

const BINARY: &[u8] = b"the new ralphy";
const DEST: &str = "paulo@192.168.1.20";

struct Fixed;

impl Fetch for Fixed {
    fn binary(&mut self, _: &Source, _: &str) -> Result<Vec<u8>> {
        Ok(BINARY.to_vec())
    }
}

/// A host that runs a daemon and gives no reason to stop or to ask.
pub(in crate::host) fn good() -> Checklist {
    Checklist {
        version: "v0.1.0-rc.30".to_owned(),
        update_in_progress: Some(false),
        needs_bytes: Some(1),
        free_bytes: Some(2),
        daemon_runs: true,
        runs_from_here: Some(true),
        starts_again: Some(true),
        consoles: Some(0),
        consoles_at_work: Some(0),
        consoles_silent: Some(0),
        runs: Some(0),
        person_present: Some(false),
    }
}

pub(in crate::host) fn json(value: &impl serde::Serialize) -> HostOutput {
    let line = serde_json::to_string(value).expect("it serializes");
    out(0, &format!("a banner\n{line}\n"), "")
}

/// The answers of the part file with `binary` in it, which gives `facts` one after the other.
pub(in crate::host) fn with_part(fake: FakeHost, binary: &[u8], facts: &[Checklist]) -> FakeHost {
    let hash = format!("{:x}  ralphy.part\n", Sha256::digest(binary));
    let mut fake = fake
        .answer("cat > ", out(0, &hash, ""))
        .answer(
            r#"ralphy.part" --version"#,
            out(0, "ralphy v0.1.0-rc.30\n", ""),
        )
        .answer("rm -f", out(0, "", ""));
    for facts in facts {
        fake = fake.answer("--checklist", json(facts));
    }
    fake
}

/// A host with the Ralphy `version`.
fn host(version: &str, facts: &[Checklist]) -> FakeHost {
    let fake = FakeHost::default()
        .answer("uname -s", out(0, "Linux\n", ""))
        .answer("--- uid", out(0, LINUX_PROBE, ""))
        .answer("daemon describe", json(&description("linux")))
        .answer(
            r#"ralphy" --version"#,
            out(0, &format!("ralphy {version}\n"), ""),
        );
    with_part(fake, BINARY, facts)
}

fn no_update() -> HostOutput {
    out(0, "null\n", "")
}

fn update_of(pid: u32, healthy: bool) -> HostOutput {
    let why = (!healthy).then_some("the new daemon did not answer");
    update_with(pid, &serde_json::json!({"healthy": healthy, "why": why}))
}

fn update_with(pid: u32, result: &serde_json::Value) -> HostOutput {
    json(&serde_json::json!({
        "expected": "v0.1.0-rc.30",
        "before": {"program": null, "args": [], "autostart": false},
        "writer": {"pid": pid, "started": 1},
        "result": result,
    }))
}

fn run(
    consent: Consent,
    fake: &mut FakeHost,
    answer: &Result<String, String>,
) -> (Result<()>, String) {
    let mut printed = Report::text(Vec::new()).with_consent(consent);
    let result = run_step(&Step::Whole, fake, answer, &mut printed);
    (
        result,
        String::from_utf8(printed.into_inner()).expect("text"),
    )
}

fn run_step(
    step: &Step,
    fake: &mut FakeHost,
    answer: &Result<String, String>,
    printed: &mut Report<Vec<u8>>,
) -> Result<()> {
    let (store, _host) = paired_by_name();
    let destination = Destination {
        dest: DEST,
        key_file: None,
        keygen: |_: &NewKey<'_>| panic!("no key is created here"),
    };
    let outside = Outside {
        version_through_tunnel: &|_| answer.clone(),
        wait: &|| {},
    };
    let here = local(store.path());
    update(
        fake,
        &here,
        (destination, step),
        (&mut Fixed, &outside),
        printed,
    )
}

#[test]
fn an_older_host_gets_the_version_of_this_computer() {
    let mut fake = host("v0.1.0-rc.29", &[good()])
        .answer("--last", no_update())
        .answer("--take-place", out(0, "", ""));
    let (result, printed) = run(Consent::Nobody, &mut fake, &Ok("v0.1.0-rc.30".to_owned()));
    result.expect("updated");
    let order = ["cat > ", "--checklist", "--take-place", "rm -f"];
    let at = order.map(|needle| fake.index_of(needle).expect(needle));
    assert!(at.is_sorted(), "{:?}", fake.commands());
    assert!(printed.contains("now has Ralphy v0.1.0-rc.30"), "{printed}");
}

#[test]
fn a_host_that_is_not_older_receives_nothing() {
    let mut newer_protocol = description("linux");
    newer_protocol.protocol_version = PEER_PROTOCOL_VERSION + 1;
    let mut newer = host("a-bare-hash", &[good()]);
    newer
        .answers
        .retain(|(needle, _)| needle != "daemon describe");
    let newer = newer.answer("daemon describe", json(&newer_protocol));
    let rows = [
        (host("v0.1.0-rc.30", &[good()]), None),
        (
            host("v0.1.0-rc.31", &[good()]),
            Some("Update this computer first"),
        ),
        (newer, Some("Update this computer first")),
    ];
    for (mut fake, refusal) in rows {
        let (result, _) = run(Consent::Given, &mut fake, &Ok("v0.1.0-rc.30".to_owned()));
        let said = result.err().map(|e| format!("{e:#}"));
        assert_eq!(said.is_some(), refusal.is_some(), "{said:?}");
        assert!(said
            .unwrap_or_default()
            .contains(refusal.unwrap_or_default()));
        assert_eq!(fake.index_of("ralphy.part"), None, "{:?}", fake.commands());
    }
}

/// Each end before the hand-over: the host keeps its Ralphy, and no part file stays.
#[test]
fn an_update_that_stops_early_removes_the_part_file() {
    let changed = |change: fn(&mut Checklist)| {
        let mut facts = good();
        change(&mut facts);
        facts
    };
    let full = changed(|f| f.free_bytes = Some(0));
    let busy = changed(|f| f.runs = Some(1));
    let busier = changed(|f| f.runs = Some(2));
    let other = changed(|f| f.version = "v0.1.0-rc.31".to_owned());
    let old = "v0.1.0-rc.29";
    let mut damaged = host(old, &[good()]);
    damaged.answers.retain(|(needle, _)| needle != "cat > ");
    let damaged = damaged.answer("cat > ", out(0, &format!("{}  x\n", "0".repeat(64)), ""));
    let mut too_old = host(old, &[]);
    let refused = out(2, "", "error: unexpected argument '--checklist' found");
    too_old = too_old.answer("--checklist", refused);
    let rows = [
        (host(old, &[full]), Consent::Given, "not enough disk space"),
        (host(old, &[busy]), Consent::Nobody, "1 run is"),
        (
            host(old, &[good(), busier]),
            Consent::Nobody,
            "new work started",
        ),
        (damaged, Consent::Given, "did not arrive correctly"),
        (too_old, Consent::Given, "needs a newer Ralphy release"),
        (
            host(old, &[good(), other]),
            Consent::Given,
            "another computer is updating",
        ),
    ];
    for (mut fake, consent, reason) in rows {
        let (result, _) = run(consent, &mut fake, &Ok("v0.1.0-rc.30".to_owned()));
        let said = format!("{:#}", result.expect_err(reason));
        assert!(said.contains(reason), "{said}");
        assert_eq!(fake.index_of("--take-place"), None, "{reason}");
        assert!(fake.index_of("rm -f").is_some(), "{reason}");
    }
}

/// The command on the host gives the reason that the operator reads.
#[test]
fn a_change_that_fails_on_the_host_is_a_failure_here() {
    let mut fake = host("v0.1.0-rc.29", &[good()])
        .answer("--last", no_update())
        .answer("--take-place", out(1, "", "Error: it went back\n"));
    let (result, _) = run(Consent::Given, &mut fake, &Ok("v0.1.0-rc.30".to_owned()));
    assert_eq!(result.expect_err("not updated").to_string(), "it went back");
}

#[test]
fn a_lost_connection_does_not_lose_the_result() {
    let lost = || out(255, "", "client_loop: send disconnect: Connection reset");
    let run_with = |healthy: bool| {
        // The host is away at first, then it still has the record of an earlier update.
        let mut fake = host("v0.1.0-rc.29", &[good()])
            .answer("--last", update_of(1, true))
            .answer("--last", lost())
            .answer("--last", update_of(1, true))
            .answer("--last", update_of(2, healthy))
            .answer("--take-place", lost());
        run(Consent::Given, &mut fake, &Ok("v0.1.0-rc.30".to_owned())).0
    };
    run_with(true).expect("updated");
    let failed = format!("{:#}", run_with(false).expect_err("it went back"));
    assert!(failed.contains("did not answer"), "{failed}");
}

#[test]
fn the_daemon_must_answer_this_computer_as_the_new_version() {
    let with = |answer: Result<&str, &str>| {
        let mut fake = host("v0.1.0-rc.29", &[good()])
            .answer("--last", no_update())
            .answer("--take-place", out(0, "", ""));
        let answer = answer.map(str::to_owned).map_err(str::to_owned);
        run(Consent::Given, &mut fake, &answer)
    };
    assert!(with(Ok("v0.1.0-rc.29")).0.is_err());
    // The host itself said that the new daemon is healthy.
    let (result, printed) = with(Err("ssh said: no"));
    result.expect("updated");
    assert!(printed.contains("ssh said: no"), "{printed}");
}

#[test]
fn an_autostart_entry_with_no_daemon_moves_to_the_installed_binary() {
    let mut facts = good();
    facts.daemon_runs = false;
    let mut fake = host("v0.1.0-rc.29", &[facts])
        .answer("--last", no_update())
        .answer("--take-place", out(0, "", ""))
        .answer("daemon install", out(0, "", ""));
    let (result, _) = run(Consent::Given, &mut fake, &Err("no daemon".to_owned()));
    result.expect("updated");
    let moved = fake.index_of(r#"ralphy" daemon install"#);
    assert!(moved.is_some(), "{:?}", fake.commands());
}

/// The update job of the daemon asks in the page: one command before, one after.
#[test]
fn the_question_is_between_two_commands_and_the_part_file_waits() {
    let answer = Ok("v0.1.0-rc.30".to_owned());
    let mut busy = good();
    busy.runs = Some(1);
    let mut first = host("v0.1.0-rc.29", &[busy.clone()]);
    let mut printed = Report::json(Vec::new());
    run_step(&Step::Prepare, &mut first, &answer, &mut printed).expect("prepared");
    assert_eq!(first.index_of("--take-place"), None);
    assert_eq!(first.index_of("rm -f"), None, "the part file stays");
    let printed = String::from_utf8(printed.into_inner()).expect("text");
    let last = printed.lines().last().expect("a line");
    let event: serde_json::Value = serde_json::from_str(last).expect("JSON");
    assert_eq!(event["event"], "decision");
    assert!(event["asks"]
        .as_str()
        .is_some_and(|asks| asks.contains("1 run is")));

    let agreed = || serde_json::from_value(event["facts"].clone()).expect("the facts");
    let finish = |facts: &Checklist| {
        let mut fake = host("v0.1.0-rc.29", std::slice::from_ref(facts))
            .answer("--last", no_update())
            .answer("--take-place", out(0, "", ""));
        let mut printed = Report::json(Vec::new());
        let result = run_step(
            &Step::Finish(Box::new(agreed())),
            &mut fake,
            &answer,
            &mut printed,
        );
        assert_eq!(fake.index_of("cat > "), None, "it was sent already");
        assert!(fake.index_of("rm -f").is_some());
        (result.is_ok(), fake.index_of("--take-place").is_some())
    };
    assert_eq!(finish(&busy), (true, true));
    busy.runs = Some(2);
    assert_eq!(
        finish(&busy),
        (false, false),
        "nobody agreed to a second run"
    );
}

/// A restart of the daemon of this computer ends the command that changes a host.
#[test]
fn a_change_whose_command_is_gone_is_read_from_the_host() {
    let read = |installed: &str, last: Vec<HostOutput>| {
        let mut fake = host(installed, &[]);
        for last in last {
            fake = fake.answer("--last", last);
        }
        let mut printed = Report::json(Vec::new());
        let sent = Step::Outcome("v0.1.0-rc.30".to_owned());
        let result = run_step(&sent, &mut fake, &Ok(String::new()), &mut printed);
        assert_eq!(fake.index_of("--take-place"), None);
        assert!(fake.index_of("rm -f").is_some());
        result.map_err(|e| format!("{e:#}"))
    };
    let running = || update_with(1, &serde_json::Value::Null);
    let ended = |healthy| update_of(1, healthy);
    let no_part = out(127, "", "not found");
    assert_eq!(read("v0.1.0-rc.30", vec![running(), ended(true)]), Ok(()));
    assert_eq!(read("v0.1.0-rc.30", vec![no_part]), Ok(()));
    let back = read("v0.1.0-rc.29", vec![running(), ended(false)]);
    assert_eq!(back, Err("the new daemon did not answer".to_owned()));
    let never = read("v0.1.0-rc.29", vec![no_update()]).expect_err("it never started");
    assert!(never.contains("did not start"), "{never}");
}

/// The operator reads what to do; what `ssh` printed is the cause.
#[test]
fn a_failure_has_plain_words_and_keeps_its_cause() {
    let timed_out = "ssh: connect to host 192.168.1.20 port 22: Connection timed out";
    let mut fake = FakeHost::default().answer("uname -s", out(255, "", timed_out));
    let (result, _) = run(Consent::Given, &mut fake, &Ok(String::new()));
    let (text, detail) = words::parts(&result.expect_err("not reached"));
    let wanted = "cannot connect to svrapp. Check that it is on and on this network";
    assert_eq!(text, wanted);
    let detail = detail.expect("a cause");
    assert!(detail.ends_with(timed_out), "{detail}");
}

/// A host with another processor gets the release, which is too old here.
#[test]
fn a_release_that_cannot_replace_a_version_is_not_sent() {
    let mut fake = host("v0.1.0-rc.29", &[good()]);
    fake.answers.retain(|(needle, _)| needle != "--- uid");
    let arm = LINUX_PROBE.replace("x86_64", "aarch64");
    let mut fake = fake.answer("--- uid", out(0, &arm, ""));
    let (result, _) = run(Consent::Given, &mut fake, &Ok(String::new()));
    let said = result.expect_err("too old").to_string();
    assert!(said.contains("needs a newer Ralphy release"), "{said}");
    assert_eq!(fake.index_of("cat > "), None, "{:?}", fake.commands());

    let offer = |source: Source| Offer {
        version: String::new(),
        target: "linux-arm64",
        source,
        folder: "a folder",
    };
    let next = Source::Release("v0.1.0-rc.52".to_owned());
    send::refuse_too_old(&offer(next)).expect("it can replace a version");
    send::refuse_too_old(&offer(Source::ThisComputer)).expect("this program can too");
}

#[test]
fn a_question_says_what_the_update_ends() {
    let asked = |change: fn(&mut Checklist)| {
        let mut facts = good();
        change(&mut facts);
        words::question("mac", &findings(Order::Older, &facts), &facts)
    };
    assert_eq!(asked(|_| {}), None);
    let busy = asked(|f| {
        f.consoles = Some(2);
        f.consoles_at_work = Some(1);
        f.runs = Some(3);
    });
    let wanted = "1 agent is still working there. 3 runs are still active there. \
                  This closes 2 consoles on mac and stops their agents";
    assert_eq!(busy.as_deref(), Some(wanted));
    let unknown = asked(|f| (f.consoles, f.runs, f.person_present) = (None, None, None));
    let wanted = "An agent may still be working there. Someone may be using Ralphy there now. \
                  This closes all consoles on mac and stops their agents";
    assert_eq!(unknown.as_deref(), Some(wanted));
}
