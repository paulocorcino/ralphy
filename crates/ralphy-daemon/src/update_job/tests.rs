use std::collections::VecDeque;
use std::ffi::OsStr;
use std::io::{Cursor, Read};
use std::time::{Duration, Instant};

use super::*;
use crate::dispatch::Child;
use crate::tests::golden;

const DECISION: &str = concat!(
    r#"{"event":"decision","from":"rc.29","to":"rc.30","#,
    r#""informs":["It moves."],"asks":"1 runs","facts":{"runs":1}}"#
);
const CHANGED: &str = "{\"event\":\"changing\"}\n{\"event\":\"updated\",\"version\":\"rc.30\"}";

struct Said(Option<Vec<u8>>);

impl Child for Said {
    fn pid(&self) -> Option<u32> {
        None
    }
    fn wait(&mut self) -> Result<Option<i32>> {
        Ok(Some(0))
    }
    fn take_output(&mut self) -> Option<Box<dyn Read + Send>> {
        let said = Cursor::new(self.0.take()?);
        Some(Box::new(said))
    }
}

/// The CLI: what each of its next commands prints, and the commands that it got.
#[derive(Clone, Default)]
struct Cli {
    prints: Arc<Mutex<VecDeque<String>>>,
    ran: Arc<Mutex<Vec<String>>>,
}

impl Cli {
    fn printing(prints: &[&str]) -> Cli {
        let cli = Cli::default();
        let mut next = cli.prints.lock().expect("not poisoned");
        next.extend(prints.iter().map(|text| (*text).to_owned()));
        drop(next);
        cli
    }

    fn ran(&self) -> Vec<String> {
        self.ran.lock().expect("not poisoned").clone()
    }
}

impl Spawner for Cli {
    fn spawn(&self, _: &OsStr, args: &[&str], _: &Path, _: Option<&str>) -> Result<Box<dyn Child>> {
        self.ran.lock().expect("not poisoned").push(args.join(" "));
        let said = self.prints.lock().expect("not poisoned").pop_front();
        let said = said.context("no command was expected")?;
        Ok(Box::new(Said(Some(said.into_bytes()))))
    }
}

/// Jobs that ask about a host after `host.update`, and run no real command.
pub(crate) fn that_ask(store: &Path) -> Arc<UpdateJobs> {
    let cli = Cli::printing(&[DECISION, ""]);
    UpdateJobs::with(store, broadcast::channel(1).0, Box::new(cli), || {})
}

/// Leave a job in `store`, as a daemon that ended does. The next daemon ends it with no command.
pub(crate) fn leave_a_job(store: &Path) {
    let own = json!({"phase": "changing", "from": env!("RALPHY_VERSION")});
    let job = json!({"format": 1, "id": "job", "this": own, "hosts": []});
    std::fs::write(path_in(store), job.to_string()).expect("the file of the job");
}

pub(crate) fn host() -> PeerDescriptor {
    let descriptor = json!({
        "daemon_id": "mac-id", "name": "mac", "avatar": "", "address": "127.0.0.1", "port": 1,
        "environment": "macos", "protocol_version": crate::peer::PEER_PROTOCOL_VERSION,
        "token": "a-token", "tunnel": {"destination": "user@mac", "peer_port": 1, "local_port": 1},
    });
    serde_json::from_value(descriptor).expect("a descriptor")
}

fn one() -> Asked {
    Asked {
        hosts: vec![host()],
        all: false,
        this_computer: false,
    }
}

struct Daemon {
    jobs: Arc<UpdateJobs>,
    heard: broadcast::Receiver<Push>,
}

impl Daemon {
    fn on(store: &Path, cli: &Cli) -> Daemon {
        let (pushes, heard) = broadcast::channel(64);
        let jobs = UpdateJobs::with(store, pushes, Box::new(cli.clone()), || {});
        Daemon { jobs, heard }
    }

    /// Wait until the host is in `phase`. Each change gives a push.
    fn wait_for(&mut self, phase: &str) -> Value {
        let limit = Instant::now() + Duration::from_secs(10);
        loop {
            let view = self.jobs.view();
            if view["job"]["hosts"][0]["phase"] == phase {
                let push = self.heard.try_recv().expect("a push for each change");
                assert_eq!(push.verb(), "updates.dirty");
                golden::check("updates.dirty", push.payload(), &[]);
                return view["job"].clone();
            }
            assert!(Instant::now() < limit, "not {phase}: {view}");
            std::thread::sleep(Duration::from_millis(5));
        }
    }
}

const PREPARE: &str = "host update user@mac --json --step prepare";
const FINISH: &str = r#"host update user@mac --json --step finish --agreed {"runs":1}"#;
const DISCARD: &str = "host update user@mac --json --step discard";
const OUTCOME: &str = "host update user@mac --json --step outcome --sent rc.30";

#[test]
fn a_host_is_updated_after_the_operator_agrees() {
    let store = tempfile::tempdir().expect("a store");
    let cli = Cli::printing(&[DECISION, CHANGED]);
    let mut daemon = Daemon::on(store.path(), &cli);
    let id = daemon.jobs.start(&one()).expect("started");
    let asked = daemon.wait_for("asking");
    golden::check("api-updates", daemon.jobs.view(), &["/job/id"]);
    assert_eq!(asked["active"], true);
    assert_eq!(cli.ran(), [PREPARE], "nothing changes before the answer");

    assert_eq!(daemon.jobs.start(&one()), Err(Refused::Running));
    assert_eq!(daemon.jobs.agree("another"), Err(Refused::NotOpen));
    daemon.jobs.agree(&id).expect("agreed");
    assert_eq!(daemon.wait_for("done")["active"], false);
    assert_eq!(cli.ran(), [PREPARE, FINISH]);
    assert_eq!(daemon.jobs.agree(&id), Err(Refused::NotOpen));
}

#[test]
fn a_no_removes_what_was_sent() {
    let store = tempfile::tempdir().expect("a store");
    let cli = Cli::printing(&[DECISION, ""]);
    let mut daemon = Daemon::on(store.path(), &cli);
    let id = daemon.jobs.start(&one()).expect("started");
    daemon.wait_for("asking");
    daemon.jobs.stop(&id).expect("stopped");
    daemon.wait_for("cancelled");
    assert_eq!(cli.ran(), [PREPARE, DISCARD]);
}

/// A version that is on its way to its place is not stopped: the host would stay half changed.
#[test]
fn a_stop_lets_the_change_of_a_host_end() {
    let store = tempfile::tempdir().expect("a store");
    let cli = Cli::printing(&[DECISION, CHANGED]);
    let sends = Arc::clone(&cli.prints);
    let mut daemon = Daemon::on(store.path(), &cli);
    let id = daemon.jobs.start(&one()).expect("started");
    daemon.wait_for("asking");
    let held = sends.lock().expect("not poisoned");
    daemon.jobs.agree(&id).expect("agreed");
    daemon.jobs.stop(&id).expect("stopped");
    assert_eq!(daemon.jobs.view()["job"]["hosts"][0]["phase"], "agreed");
    drop(held);
    daemon.wait_for("done");
    assert_eq!(cli.ran(), [PREPARE, FINISH]);
}

/// The command that sends the new version runs to its end, and nobody is asked then.
#[test]
fn a_stop_while_the_version_is_sent_asks_nothing() {
    let store = tempfile::tempdir().expect("a store");
    let cli = Cli::printing(&[DECISION, ""]);
    let sends = Arc::clone(&cli.prints);
    let mut daemon = Daemon::on(store.path(), &cli);
    let held = sends.lock().expect("not poisoned");
    let id = daemon.jobs.start(&one()).expect("started");
    daemon.wait_for("preparing");
    daemon.jobs.stop(&id).expect("stopped");
    drop(held);
    daemon.wait_for("cancelled");
    assert_eq!(cli.ran(), [PREPARE, DISCARD]);
}

#[test]
fn a_failure_has_a_reason() {
    for (said, reason, detail) in [
        (
            r#"{"event":"failed","message":"no space","detail":"1 MB"}"#,
            "no space",
            json!("1 MB"),
        ),
        ("a crash", "the update stopped. Try again", json!(null)),
    ] {
        let store = tempfile::tempdir().expect("a store");
        let mut daemon = Daemon::on(store.path(), &Cli::printing(&[said]));
        daemon.jobs.start(&one()).expect("started");
        let host = daemon.wait_for("failed")["hosts"][0].clone();
        assert_eq!((&host["why"], &host["detail"]), (&json!(reason), &detail));
    }
}

/// The command of the old daemon is gone, whatever it did last.
#[test]
fn a_new_daemon_goes_on_with_the_job() {
    let rows = [
        ("preparing", false, DECISION, "asking", PREPARE),
        ("asking", false, DECISION, "asking", PREPARE),
        ("agreed", false, DECISION, "asking", PREPARE),
        ("agreed", true, "", "cancelled", DISCARD),
        ("changing", false, CHANGED, "done", OUTCOME),
        ("changing", true, CHANGED, "done", OUTCOME),
    ];
    for (left, stop, says, end, runs) in rows {
        let store = tempfile::tempdir().expect("a store");
        let decision = json!({"from": "rc.29", "to": "rc.30", "informs": [], "facts": {}});
        let job = json!({"format": 1, "id": "job", "stop": stop, "hosts": [
            {"daemon_id": "mac-id", "name": "mac", "destination": "user@mac", "phase": left,
             "decision": decision},
        ]});
        std::fs::write(path_in(store.path()), job.to_string()).expect("the file of the job");
        let cli = Cli::printing(&[says]);
        let mut daemon = Daemon::on(store.path(), &cli);
        daemon.jobs.resume();
        daemon.wait_for(end);
        assert_eq!(cli.ran(), [runs], "{left}, stop: {stop}");
    }
}

#[test]
fn a_job_in_an_unknown_format_ends_with_that_reason() {
    let store = tempfile::tempdir().expect("a store");
    std::fs::write(
        path_in(store.path()),
        r#"{"format":2,"id":"job","hosts":[]}"#,
    )
    .expect("the file");
    let cli = Cli::printing(&[DECISION]);
    let mut daemon = Daemon::on(store.path(), &cli);
    daemon.jobs.resume();
    let job = daemon.jobs.view()["job"].clone();
    assert_eq!(job["active"], false);
    let ended = job["ended"].as_str().expect("a reason");
    assert!(ended.contains("cannot continue"), "{ended}");
    assert_eq!(cli.ran(), Vec::<String>::new());

    daemon.jobs.start(&one()).expect("a new job can start");
    daemon.wait_for("asking");
}

mod all;
