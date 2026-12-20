//! A console starts inside its container through `ralphy console-launcher`,
//! and ends with it. The daemon's `Session` drives the real launcher binary
//! and the `console_tree_test_child` helper in a real PTY.
#![expect(
    clippy::tests_outside_test_module,
    reason = "an integration test crate is the test module"
)]

use std::path::Path;
use std::process::{Child, Command, ExitStatus, Stdio};
use std::time::{Duration, Instant};

const LAUNCHER: &str = env!("CARGO_BIN_EXE_ralphy");
const CHILD: &str = env!("CARGO_BIN_EXE_console_tree_test_child");

/// Waits at most `limit` for `child` to exit; a child still running is ended.
fn wait_within(child: &mut Child, limit: Duration) -> Option<ExitStatus> {
    let deadline = Instant::now() + limit;
    while Instant::now() < deadline {
        if let Some(status) = child.try_wait().expect("polling the launcher") {
            return Some(status);
        }
        std::thread::sleep(Duration::from_millis(50));
    }
    child.kill().expect("ending a launcher that did not exit");
    None
}

/// Runs the launcher with `args`, its output in `out`, for at most 20 s.
fn run_launcher(args: &[&std::ffi::OsStr], out: &Path) -> (u32, Option<ExitStatus>) {
    let file = std::fs::File::create(out).expect("an output file");
    let mut child = Command::new(LAUNCHER)
        .arg("console-launcher")
        .args(args)
        .stdin(Stdio::null())
        .stdout(file)
        .spawn()
        .expect("starting the launcher");
    let pid = child.id();
    (pid, wait_within(&mut child, Duration::from_secs(20)))
}

#[test]
fn the_launcher_enters_its_cgroup_leaf() {
    let leaf = tempfile::tempdir().expect("a leaf directory");
    let procs = leaf.path().join("cgroup.procs");
    let out = leaf.path().join("out.txt");
    let (pid, status) = run_launcher(
        &[
            "--cgroup".as_ref(),
            leaf.path().as_os_str(),
            "--".as_ref(),
            CHILD.as_ref(),
            "procs".as_ref(),
            procs.as_os_str(),
        ],
        &out,
    );
    let text = std::fs::read_to_string(&out).expect("the launcher's output");
    assert!(status.is_some_and(|s| s.success()), "{status:?}: {text}");
    assert!(text.contains(&format!("procs={pid}")), "{text}");
}

#[cfg(windows)]
mod windows {
    use super::*;

    use std::path::PathBuf;
    use std::sync::mpsc::Receiver;

    use ralphy_daemon::session::{Containers, Session, SessionSpec};
    use ralphy_proc_util::container::ReadyEvent;
    use ralphy_proc_util::pid_is_alive;
    use ralphy_pty::{CURSOR_POSITION_REPLY, CURSOR_POSITION_REQUEST};

    fn containers() -> Containers {
        Containers::detect(PathBuf::from(LAUNCHER)).expect("the containers of this platform")
    }

    fn spec(args: &[&std::ffi::OsStr]) -> SessionSpec {
        SessionSpec {
            program: CHILD.into(),
            args: args.iter().map(|a| a.to_os_string()).collect(),
            cwd: std::env::temp_dir(),
            rows: 24,
            cols: 80,
            env: Vec::new(),
            name: None,
            status: None,
            unreported_reason: None,
            start_notice: None,
            conversation: None,
        }
    }

    /// A console's output, read until `needle` within 10 s. Answers the
    /// cursor query `ConPTY` sends at start, as a terminal does.
    struct Console {
        session: Session,
        rx: Receiver<Vec<u8>>,
        text: String,
    }

    impl Console {
        fn start(id: u64, containers: &Containers) -> Self {
            let mut session =
                Session::spawn_in(spec(&[]), id, Some(containers)).expect("the console starts");
            let mut output = session.take_output();
            let (tx, rx) = std::sync::mpsc::channel();
            std::thread::spawn(move || {
                while let Some(chunk) = output.blocking_recv() {
                    if tx.send(chunk).is_err() {
                        break;
                    }
                }
            });
            Self {
                session,
                rx,
                text: String::new(),
            }
        }

        fn read_until(&mut self, needle: &str) {
            let deadline = Instant::now() + Duration::from_secs(10);
            while !self.text.contains(needle) {
                assert!(
                    Instant::now() < deadline,
                    "no {needle:?} within 10 s; got:\n{}",
                    self.text
                );
                let Ok(chunk) = self.rx.recv_timeout(Duration::from_millis(50)) else {
                    continue;
                };
                if chunk
                    .windows(CURSOR_POSITION_REQUEST.len())
                    .any(|w| w == CURSOR_POSITION_REQUEST)
                {
                    self.session
                        .write(CURSOR_POSITION_REPLY)
                        .expect("answering the cursor query");
                }
                self.text.push_str(&String::from_utf8_lossy(&chunk));
            }
        }

        /// The pids the child printed: its own, then its grandchild's.
        fn pids(&self) -> Vec<u32> {
            self.text
                .split("pid=")
                .skip(1)
                .filter_map(|rest| {
                    let digits: String = rest.chars().take_while(char::is_ascii_digit).collect();
                    digits.parse().ok()
                })
                .collect()
        }
    }

    #[test]
    fn closing_a_console_ends_its_whole_tree() {
        let containers = containers();
        let mut console = Console::start(41, &containers);
        console.read_until("ready");
        let pids = console.pids();
        assert_eq!(pids.len(), 2, "{}", console.text);
        assert!(pids.iter().all(|&pid| pid_is_alive(pid)), "{pids:?}");

        console.session.close();

        let deadline = Instant::now() + Duration::from_secs(5);
        while pids.iter().any(|&pid| pid_is_alive(pid)) && Instant::now() < deadline {
            std::thread::sleep(Duration::from_millis(50));
        }
        let alive: Vec<_> = pids.iter().filter(|&&pid| pid_is_alive(pid)).collect();
        assert!(alive.is_empty(), "still alive after close: {alive:?}");
    }

    #[test]
    fn the_launcher_waits_for_the_assignment() {
        let dir = tempfile::tempdir().expect("a directory");
        let out = dir.path().join("out.txt");
        let name = format!("ralphy-test-ready-{}", std::process::id());
        let _never_set = ReadyEvent::create(&name).expect("the ready event");
        let (_, status) = run_launcher(
            &[
                "--wait-event".as_ref(),
                name.as_ref(),
                "--".as_ref(),
                CHILD.as_ref(),
            ],
            &out,
        );
        let text = std::fs::read_to_string(&out).expect("the launcher's output");
        assert_eq!(status.and_then(|s| s.code()), Some(125), "{text}");
        assert!(!text.contains("pid="), "the agent started: {text}");
    }

    #[test]
    #[cfg(debug_assertions)]
    fn a_failed_assignment_starts_nothing() {
        let dir = tempfile::tempdir().expect("a directory");
        let mark = dir.path().join("started");
        let containers = containers().failing_assignments();
        let spec = spec(&["mark".as_ref(), mark.as_os_str()]);

        let started = Session::spawn_in(spec, 43, Some(&containers));

        assert!(started.is_err(), "a console whose job refused it started");
        std::thread::sleep(Duration::from_secs(2));
        assert!(!mark.exists(), "the agent of a refused console ran");
    }

    /// Clears the "ignore Ctrl+C" flag of this test process, which its
    /// children inherit: a test runner that starts a test in a new process
    /// group sets it (measured with nextest: with it set, no handler of the
    /// agent ran and the launcher lived without its own).
    #[expect(unsafe_code, reason = "FFI: SetConsoleCtrlHandler")]
    fn hear_ctrl_c() {
        // The `Win32_System_Console` feature of windows-sys is on through
        // ralphy-proc-util.
        use windows_sys::Win32::System::Console::SetConsoleCtrlHandler;
        // SAFETY: a null routine with FALSE only clears the flag; no pointer is read.
        let cleared = unsafe { SetConsoleCtrlHandler(None, 0) };
        assert_ne!(cleared, 0, "{}", std::io::Error::last_os_error());
    }

    #[test]
    fn ctrl_c_reaches_the_agent_and_the_console_lives() {
        hear_ctrl_c();
        let containers = containers();
        let mut console = Console::start(44, &containers);
        console.read_until("ready");

        console.session.write(b"\x03").expect("typing Ctrl+C");
        console.read_until("got ctrl-c");
        std::thread::sleep(Duration::from_millis(500));

        assert!(!console.session.has_exited(), "{}", console.text);
        assert!(
            console.pids().iter().all(|&pid| pid_is_alive(pid)),
            "{}",
            console.text
        );
    }

    #[test]
    fn a_console_child_sees_its_console_id() {
        let containers = containers();
        let mut console = Console::start(45, &containers);
        console.read_until("ready");
        assert!(console.text.contains("console=45"), "{}", console.text);
    }
}
