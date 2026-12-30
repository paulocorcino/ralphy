//! Update all: this computer, and then one host at a time.

use super::*;
use crate::update_record::{Before, UpdateRecord, UpdateResult, Writer};

const NO_QUESTION: &str =
    r#"{"event":"decision","from":"rc.29","to":"rc.30","informs":[],"asks":null,"facts":{}}"#;

fn all(names: &[&str], this_computer: bool) -> Asked {
    let called = |name: &&str| {
        let mut host = host();
        (host.daemon_id, host.name) = (format!("{name}-id"), (*name).to_owned());
        host.tunnel.as_mut().expect("a tunnel").destination = (*name).to_owned();
        host
    };
    Asked {
        hosts: names.iter().map(called).collect(),
        all: true,
        this_computer,
    }
}

impl Daemon {
    /// The job once nothing is left to do.
    fn end(&self) -> Value {
        self.until(|job| job["active"] == false)
    }

    fn until(&self, there: impl Fn(&Value) -> bool) -> Value {
        let limit = Instant::now() + Duration::from_secs(10);
        loop {
            let job = self.jobs.view()["job"].clone();
            if there(&job) {
                return job;
            }
            assert!(Instant::now() < limit, "not there: {job}");
            std::thread::sleep(Duration::from_millis(5));
        }
    }
}

fn phases(job: &Value) -> Vec<&str> {
    let hosts = job["hosts"].as_array().expect("hosts");
    hosts
        .iter()
        .filter_map(|host| host["phase"].as_str())
        .collect()
}

#[test]
fn a_host_that_needs_an_answer_is_skipped_and_the_next_one_is_updated() {
    let store = tempfile::tempdir().expect("a store");
    let failed = r#"{"event":"failed","message":"no answer"}"#;
    let went_back = concat!(
        "{\"event\":\"changing\"}\n",
        r#"{"event":"failed","message":"it went back"}"#
    );
    let prints = [
        DECISION,
        "",
        failed,
        NO_QUESTION,
        went_back,
        NO_QUESTION,
        CHANGED,
    ];
    let cli = Cli::printing(&prints);
    let daemon = Daemon::on(store.path(), &cli);
    let asked = all(&["busy", "off", "bad", "good"], false);
    daemon.jobs.start(&asked).expect("started");
    let job = daemon.end();
    assert_eq!(phases(&job), ["skipped", "skipped", "failed", "done"]);
    assert_eq!(job["hosts"][1]["why"], "no answer");
    let steps: Vec<String> = cli
        .ran()
        .iter()
        .map(|ran| {
            ran.replace("host update ", "")
                .replace("--json --step ", "")
        })
        .collect();
    assert_eq!(
        steps,
        [
            "busy prepare",
            "busy discard",
            "off prepare",
            "bad prepare",
            "bad finish --agreed {}",
            "good prepare",
            "good finish --agreed {}",
        ]
    );
}

#[test]
fn a_stop_ends_the_job_after_the_host_in_progress() {
    let store = tempfile::tempdir().expect("a store");
    let cli = Cli::printing(&[NO_QUESTION, CHANGED]);
    let sends = Arc::clone(&cli.prints);
    let daemon = Daemon::on(store.path(), &cli);
    let held = sends.lock().expect("not poisoned");
    let id = daemon
        .jobs
        .start(&all(&["one", "two"], false))
        .expect("started");
    daemon.until(|job| job["hosts"][0]["phase"] == "preparing");
    daemon.jobs.stop(&id).expect("stopped");
    drop(held);
    assert_eq!(phases(&daemon.end()), ["done", "cancelled"]);
}

#[test]
fn this_computer_is_the_first_and_a_new_daemon_goes_on() {
    let store = tempfile::tempdir().expect("a store");
    let cli = Cli::printing(&["no internet", crate::release::HANDOFF_READY]);
    let daemon = Daemon::on(store.path(), &cli);
    daemon
        .jobs
        .start(&all(&["mac"], true))
        .expect("the first job");
    let job = daemon.end();
    assert_eq!(
        job["this"],
        json!({"phase": "failed", "why": "no internet"})
    );
    assert_eq!(phases(&job), ["cancelled"], "it would get the old version");

    daemon.jobs.start(&all(&["mac"], true)).expect("started");
    let hand_over = format!("update --handoff {}", std::process::id());
    daemon.until(|_| cli.ran().len() == 2);
    assert_eq!(cli.ran(), [hand_over.clone(), hand_over]);
    let left = daemon.jobs.view()["job"].clone();
    assert_eq!(left["this"]["phase"], "changing");
    assert_eq!(phases(&left), ["waiting"], "the new daemon does it");
    let id = left["id"].as_str().expect("an id");
    daemon.jobs.stop(id).expect("stopped");
    let stopped = daemon.jobs.view()["job"].clone();
    assert_eq!(phases(&stopped), ["cancelled"]);
    assert_eq!(stopped["active"], true, "this computer did not end");
}

#[test]
fn the_reason_of_an_earlier_update_is_not_the_reason_of_this_one() {
    let store = tempfile::tempdir().expect("a store");
    let writer = Writer::this_process();
    let end = UpdateResult {
        healthy: false,
        why: Some("no answer last week".to_owned()),
    };
    let earlier = json!({
        "expected": "rc.30", "before": {"program": null, "args": [], "autostart": false},
        "writer": writer, "result": end,
    });
    std::fs::write(store.path().join("update-record.json"), earlier.to_string()).expect("a file");
    let own = json!({
        "phase": "changing", "from": env!("RALPHY_VERSION"), "earlier": writer,
    });
    let job = json!({"format": 1, "id": "job", "all": true, "this": own, "hosts": []});
    std::fs::write(path_in(store.path()), job.to_string()).expect("the file of the job");
    let daemon = Daemon::on(store.path(), &Cli::default());
    daemon.jobs.resume();
    let why = daemon.end()["this"]["why"].clone();
    assert_eq!(why, "the new version did not start its update");
}

/// The new daemon can start before the update knows if it stays, so it waits for that.
#[test]
fn a_new_daemon_updates_the_hosts_only_when_it_has_the_new_version() {
    let now = env!("RALPHY_VERSION");
    for (from, own, host) in [("rc.29", "done", "done"), (now, "failed", "cancelled")] {
        let store = tempfile::tempdir().expect("a store");
        let mut record = UpdateRecord {
            expected: "rc.30".to_owned(),
            before: Before {
                program: None,
                args: Vec::new(),
                autostart: false,
            },
            writer: Writer::this_process(),
            in_place: true,
            result: None,
        };
        record.write_in(store.path()).expect("the record");
        let mac = json!({
            "daemon_id": "mac-id", "name": "mac", "destination": "mac", "phase": "waiting",
        });
        let job = json!({
            "format": 1, "id": "job", "all": true, "hosts": [mac],
            "this": {"phase": "changing", "from": from},
        });
        std::fs::write(path_in(store.path()), job.to_string()).expect("the file of the job");
        let cli = Cli::printing(&[NO_QUESTION, CHANGED]);
        let daemon = Daemon::on(store.path(), &cli);
        daemon.jobs.resume();
        // Longer than two looks at the record.
        std::thread::sleep(Duration::from_millis(250));
        assert_eq!(
            cli.ran(),
            Vec::<String>::new(),
            "the update can still go back"
        );

        record.result = Some(UpdateResult {
            healthy: own == "done",
            why: (own == "failed").then(|| "no answer in time".to_owned()),
        });
        record.write_in(store.path()).expect("the record");
        let job = daemon.end();
        assert_eq!(
            (&job["this"]["phase"], phases(&job)),
            (&json!(own), vec![host])
        );
        if own == "failed" {
            assert_eq!(job["this"]["why"], "no answer in time");
        }
    }
}
