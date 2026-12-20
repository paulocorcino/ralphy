use std::io::{BufRead, BufReader};
use std::process::{Command, Stdio};
use std::time::{Duration, Instant};

use super::*;

/// Set only in a helper process: `leader` or `job`.
const ROLE: &str = "RALPHY_GROUP_TEST_ROLE";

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

/// The helpers of the test below; a plain run returns at once.
#[test]
fn helper_process() {
    match std::env::var(ROLE).as_deref() {
        Ok("leader") => lead(),
        Ok("job") => std::thread::sleep(Duration::from_secs(60)),
        _ => {}
    }
}

/// Starts a session, then a job in a process group of its own, as a
/// job-control shell does with `cmd &`, prints the job's pid and waits.
#[expect(unsafe_code, reason = "FFI: libc::setsid in a helper process")]
fn lead() {
    // SAFETY: setsid takes no argument and touches no memory.
    unsafe { libc::setsid() };
    let mut job = helper("job");
    crate::own_process_group(&mut job);
    let mut job = job.stdout(Stdio::null()).spawn().expect("spawn the job");
    println!("job={}", job.id());
    std::thread::sleep(Duration::from_secs(60));
    job.kill().expect("end the job");
    job.wait().expect("reap the job");
}

#[test]
fn ending_a_console_ends_a_job_in_a_group_of_its_own() {
    let mut leader = helper("leader")
        .stdout(Stdio::piped())
        .stderr(Stdio::null())
        .spawn()
        .expect("spawn the leader");
    let out = leader.stdout.take().expect("the leader's stdout");
    let job: u32 = BufReader::new(out)
        .lines()
        .map_while(Result::ok)
        .find_map(|line| line.strip_prefix("job=")?.parse().ok())
        .expect("the leader prints the job's pid");
    let console = ProcessGroup::new(leader.id());
    let members = console.members().expect("the members");
    console.end().expect("end the console");
    leader.wait().expect("reap the leader");
    let deadline = Instant::now() + Duration::from_secs(10);
    while crate::pid::pid_is_alive(job) && Instant::now() < deadline {
        std::thread::sleep(Duration::from_millis(20));
    }
    let alive = crate::pid::pid_is_alive(job);
    if alive {
        crate::pid::kill_pid(job);
    }
    assert!(
        members.contains(&job),
        "the job is not a member: {members:?}"
    );
    assert!(!alive, "the job outlived its console");
}
