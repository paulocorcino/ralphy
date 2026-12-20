//! A Windows job per console, proved on a real helper child and its
//! grandchildren: who is a member, what ends them, and what the port reports.
#![cfg(windows)]
#![expect(
    clippy::tests_outside_test_module,
    reason = "an integration test crate is the test module"
)]

use std::io::{BufRead, BufReader, Write};
use std::process::{Child, ChildStdin, Command, Stdio};
use std::sync::mpsc::{self, Receiver};
use std::time::{Duration, Instant};

use ralphy_proc_util::container::{
    process_facts, wait_ready, Job, JobPort, MemberEvent, ReadyEvent,
};
use ralphy_proc_util::pid_is_alive;

const WAIT: Duration = Duration::from_secs(10);

/// The helper child, killed when the test ends, with its stdin and stdout lines.
struct TestChild {
    child: Child,
    stdin: Option<ChildStdin>,
    lines: Receiver<String>,
}

impl TestChild {
    fn spawn(args: &[&str]) -> Self {
        let mut child = Command::new(env!("CARGO_BIN_EXE_container_test_child"))
            .args(args)
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .stderr(Stdio::null())
            .spawn()
            .expect("spawn the helper child");
        let stdout = child.stdout.take().expect("piped stdout");
        let (tx, lines) = mpsc::channel();
        std::thread::spawn(move || {
            for line in BufReader::new(stdout).lines().map_while(Result::ok) {
                if tx.send(line).is_err() {
                    break;
                }
            }
        });
        let stdin = child.stdin.take();
        Self {
            child,
            stdin,
            lines,
        }
    }

    fn line(&self) -> String {
        self.lines
            .recv_timeout(WAIT)
            .expect("a line from the helper child")
    }

    /// Tells the child to start its grandchildren; returns the `pid=` and `left=` lines.
    fn go(&mut self) -> (Vec<u32>, Vec<u32>) {
        let stdin = self.stdin.as_mut().expect("stdin is open");
        stdin.write_all(b"go\n").expect("write go");
        stdin.flush().expect("flush go");
        let (mut members, mut left) = (Vec::new(), Vec::new());
        loop {
            let line = self.line();
            if line == "ready" {
                return (members, left);
            }
            if let Some(pid) = line.strip_prefix("pid=") {
                members.push(pid.parse().expect("a pid"));
            } else {
                let pid = line.strip_prefix("left=").expect("a pid= or left= line");
                left.push(pid.parse().expect("a pid"));
            }
        }
    }
}

impl Drop for TestChild {
    fn drop(&mut self) {
        if self.child.kill().is_ok() {
            self.child.wait().expect("wait for the killed helper child");
        }
    }
}

/// Spawns the helper with `args`, assigns it to `job`, then starts its grandchildren.
fn assigned_tree(job: &Job, args: &[&str]) -> (TestChild, Vec<u32>, Vec<u32>) {
    let mut child = TestChild::spawn(args);
    let root: u32 = child
        .line()
        .strip_prefix("pid=")
        .expect("pid line")
        .parse()
        .expect("pid");
    assert_eq!(root, child.child.id());
    job.assign(root).expect("assign the helper child");
    let (grandchildren, left) = child.go();
    (child, grandchildren, left)
}

fn all_end_within(pids: &[u32], within: Duration) -> bool {
    let deadline = Instant::now() + within;
    while Instant::now() < deadline {
        if pids.iter().all(|&pid| !pid_is_alive(pid)) {
            return true;
        }
        std::thread::sleep(Duration::from_millis(20));
    }
    false
}

fn key() -> u64 {
    u64::from(std::process::id())
}

#[test]
fn a_job_holds_a_grandchild_born_after_the_assign() {
    let port = JobPort::new().expect("port");
    let job = Job::create(&port, key()).expect("job");
    let (child, grandchildren, _) = assigned_tree(&job, &["2"]);
    let members = job.members().expect("members");
    assert!(members.contains(&child.child.id()), "{members:?}");
    for pid in &grandchildren {
        assert!(members.contains(pid), "grandchild {pid} not in {members:?}");
    }
}

#[test]
fn ending_a_job_ends_every_member() {
    let port = JobPort::new().expect("port");
    let job = Job::create(&port, key()).expect("job");
    let (child, mut tree, _) = assigned_tree(&job, &["2"]);
    job.end().expect("end the job");
    tree.push(child.child.id());
    assert!(all_end_within(&tree, WAIT), "{tree:?} still alive");
}

#[test]
fn dropping_the_job_ends_its_members() {
    let port = JobPort::new().expect("port");
    let job = Job::create(&port, key()).expect("job");
    let (child, mut tree, _) = assigned_tree(&job, &["2"]);
    drop(job);
    tree.push(child.child.id());
    assert!(all_end_within(&tree, WAIT), "{tree:?} still alive");
}

#[test]
fn the_port_reports_a_member_that_enters_and_leaves() {
    let port = JobPort::new().expect("port");
    let key = key() + 7;
    let job = Job::create(&port, key).expect("job");
    let (mut child, _, _) = assigned_tree(&job, &["0"]);
    let pid = child.child.id();
    drop(child.stdin.take());
    child
        .child
        .wait()
        .expect("the helper child exits when stdin closes");
    let mut seen = Vec::new();
    while let Some(event) = port.next(Duration::from_secs(2)) {
        seen.push(event);
        if event == (key, MemberEvent::Left(pid)) {
            break;
        }
    }
    assert!(seen.contains(&(key, MemberEvent::Entered(pid))), "{seen:?}");
    assert!(seen.contains(&(key, MemberEvent::Left(pid))), "{seen:?}");
}

#[test]
fn a_child_that_asks_for_breakaway_leaves_the_job() {
    let port = JobPort::new().expect("port");
    let job = Job::create(&port, key()).expect("job");
    let (_child, grandchildren, left) = assigned_tree(&job, &["1", "--leave-job"]);
    assert_eq!(left.len(), 1, "one child asked for breakaway");
    let gone = left[0];
    let members = job.members().expect("members");
    assert!(members.contains(&grandchildren[0]), "{members:?}");
    assert!(!members.contains(&gone), "{gone} is still in {members:?}");
    // It is in no job of this test now; a second job takes it and ends it.
    let reaper = Job::create(&port, key() + 1).expect("reaper job");
    reaper.assign(gone).expect("assign the child that left");
    reaper.end().expect("end the child that left");
}

#[test]
fn process_facts_are_known_or_unknown() {
    let me = process_facts(std::process::id());
    assert!(me.created.is_some(), "{me:?}");
    assert_eq!(me.exe, Some(std::env::current_exe().expect("current_exe")));
    assert!(me.commit.is_some_and(|bytes| bytes > 0), "{me:?}");

    let mut child = TestChild::spawn(&["0"]);
    let pid = child.child.id();
    child.child.kill().expect("kill the helper child");
    child.child.wait().expect("wait for the helper child");
    drop(child);
    let gone = process_facts(pid);
    assert_eq!(gone.pid, pid);
    assert_eq!(
        (
            gone.created,
            gone.exe,
            gone.parent,
            gone.memory,
            gone.commit,
            gone.cpu_ms
        ),
        (None, None, None, None, None, None)
    );
}

#[test]
fn wait_ready_returns_on_the_event_and_fails_on_timeout() {
    let name = format!("Local\\ralphy-test-ready-{}", std::process::id());
    let event = ReadyEvent::create(&name).expect("create the event");
    let setter = std::thread::spawn(move || {
        std::thread::sleep(Duration::from_millis(100));
        event.set().expect("set the event");
        event
    });
    wait_ready(&name, WAIT).expect("the event was set");
    drop(setter.join().expect("the setter thread"));

    let never = format!("Local\\ralphy-test-never-{}", std::process::id());
    let _unset = ReadyEvent::create(&never).expect("create the second event");
    let started = Instant::now();
    let err = wait_ready(&never, Duration::from_millis(200)).expect_err("nobody set it");
    assert_eq!(err.kind(), std::io::ErrorKind::TimedOut);
    // WaitForSingleObject counts in timer ticks (15.6 ms by default) and can
    // return one tick early: a release run measured less than 200 ms.
    let tick = Duration::from_millis(16);
    assert!(started.elapsed() + tick >= Duration::from_millis(200));
}
