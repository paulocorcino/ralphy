use std::io::{BufRead, BufReader};
use std::process::{Child, Command, Stdio};
use std::time::{Duration, Instant};

use super::*;

/// Set only in a helper process: `leader` or `job`.
const ROLE: &str = "RALPHY_GROUP_TEST_ROLE";

/// How long a test waits for a process to end.
const WAIT: Duration = Duration::from_secs(10);

fn helper(role: &str) -> Command {
    let mut cmd = Command::new(std::env::current_exe().expect("current_exe"));
    cmd.args([
        "--exact",
        "container::group::tests::helper_process",
        "--nocapture",
    ]);
    cmd.env(ROLE, role);
    cmd
}

/// The helpers of the tests below; a plain run returns at once.
#[test]
fn helper_process() {
    match std::env::var(ROLE).as_deref() {
        Ok("leader") => lead(),
        Ok("job") => std::thread::sleep(Duration::from_secs(60)),
        _ => {}
    }
}

/// Starts a session, then a job in a process group of its own, as a
/// job-control shell does with `cmd &`, prints the job's pid and waits. It
/// never ends the job: only the console's end may.
#[expect(unsafe_code, reason = "FFI: libc::setsid in a helper process")]
fn lead() {
    // SAFETY: setsid takes no argument and touches no memory.
    unsafe { libc::setsid() };
    let mut job = helper("job");
    crate::own_process_group(&mut job);
    let mut job = job.stdout(Stdio::null()).spawn().expect("spawn the job");
    println!("job={}", job.id());
    std::thread::sleep(Duration::from_secs(60));
    job.wait().expect("reap the job");
}

/// A leader with its job running, and the job's pid.
fn leader_with_a_job() -> (Child, u32) {
    let mut leader = helper("leader")
        .stdout(Stdio::piped())
        .stderr(Stdio::null())
        .spawn()
        .expect("spawn the leader");
    let out = leader.stdout.take().expect("the leader's stdout");
    let job = BufReader::new(out)
        .lines()
        .map_while(Result::ok)
        .find_map(|line| line.strip_prefix("job=")?.parse().ok())
        .expect("the leader prints the job's pid");
    (leader, job)
}

/// Whether `pid` has ended. A zombie has ended: its new parent reaps it.
fn ended(pid: u32) -> bool {
    let zombie = std::fs::read_to_string(format!("/proc/{pid}/stat"))
        .ok()
        .and_then(|stat| Some(stat.rsplit_once(')')?.1.trim_start().starts_with('Z')))
        .unwrap_or(false);
    zombie || !crate::pid::pid_is_alive(pid)
}

fn wait_until(mut done: impl FnMut() -> bool) -> bool {
    let deadline = Instant::now() + WAIT;
    while !done() && Instant::now() < deadline {
        std::thread::sleep(Duration::from_millis(20));
    }
    done()
}

#[test]
fn ending_a_console_ends_a_job_in_a_group_of_its_own() {
    let (mut leader, job) = leader_with_a_job();
    let console = ProcessGroup::new(leader.id());
    let members = console.members().expect("the members");

    console.end().expect("end the console");

    let leader_ended = wait_until(|| leader.try_wait().is_ok_and(|status| status.is_some()));
    let job_ended = wait_until(|| ended(job));
    if !leader_ended {
        leader.kill().expect("kill the leader");
    }
    if !job_ended {
        crate::pid::kill_pid(job);
    }
    leader.wait().expect("reap the leader");
    assert!(
        members.contains(&job),
        "the job is not a member: {members:?}"
    );
    assert!(leader_ended, "the leader outlived its console");
    assert!(job_ended, "the job outlived its console");
}

#[test]
fn a_leader_pid_that_names_another_process_ends_nothing() {
    let (mut leader, job) = leader_with_a_job();
    let real = ProcessGroup::new(leader.id());
    let other = ProcessGroup {
        leader: leader.id(),
        leader_created: real.leader_created.map(|created| created + 1),
    };

    let members = other.members().expect("the members");
    other.end().expect("end the other console");
    let job_lived = !ended(job);

    real.end().expect("end the real console");
    leader.wait().expect("reap the leader");
    assert!(members.is_empty(), "{members:?}");
    assert!(job_lived, "a console ended a session that is not its own");
}
