//! A child in a new session, and the end of it with the process that waits for
//! it, on a real helper child.
#![cfg(unix)]
#![expect(
    clippy::tests_outside_test_module,
    reason = "an integration test crate is the test module"
)]

use std::io::{BufRead, BufReader};
use std::os::unix::process::ExitStatusExt;
use std::process::{Command, Stdio};
use std::time::{Duration, Instant};

use ralphy_proc_util::pid_is_alive;

#[test]
#[expect(
    unsafe_code,
    reason = "FFI: libc::kill sends one signal to the helper child"
)]
fn a_stop_signal_ends_the_session_that_is_waited_for() {
    for signal in [libc::SIGINT, libc::SIGTERM, libc::SIGHUP] {
        let mut waiting = Command::new(env!("CARGO_BIN_EXE_own_session_test_child"))
            .stdin(Stdio::null())
            .stdout(Stdio::piped())
            .spawn()
            .expect("the helper starts");
        let output = waiting.stdout.take().expect("a pipe");
        let mut lines: Vec<String> = BufReader::new(output)
            .lines()
            .take(2)
            .map(|line| line.expect("a line"))
            .collect();
        lines.sort();
        let [pid, leader] = lines.as_slice() else {
            panic!("two lines: {lines:?}");
        };
        assert_eq!(leader, "leader", "the child leads a session of its own");
        let held: u32 = pid.parse().expect("a pid");

        let pid = libc::pid_t::try_from(waiting.id()).expect("a pid fits in pid_t");
        // SAFETY: kill(2) takes plain integers; the pid is our own live child.
        assert_eq!(unsafe { libc::kill(pid, signal) }, 0);
        let status = waiting.wait().expect("the helper ends");
        assert_eq!(status.signal(), Some(signal), "the default action");
        let deadline = Instant::now() + Duration::from_secs(5);
        while pid_is_alive(held) {
            assert!(Instant::now() < deadline, "the session outlives {signal}");
            std::thread::sleep(Duration::from_millis(20));
        }
    }
}
