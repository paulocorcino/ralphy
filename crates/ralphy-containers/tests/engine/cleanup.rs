//! The real script of the cleanup, on processes of this machine.

use std::io::{BufRead as _, BufReader};
use std::path::Path;
use std::process::{Child, Command, Stdio};

use ralphy_containers::{Limits, ShellStays, ShellToken};

use crate::Fake;

const USUAL: &str = "/usr/bin:/bin";

/// A process with a token in a session of its own, and its job, which has none.
struct Shell {
    token: ShellToken,
    leader: Child,
    job: u32,
}

impl Shell {
    fn start(token: ShellToken) -> Self {
        let mut command = Command::new(env!("CARGO_BIN_EXE_shell_test_child"));
        command
            .env("RALPHY_SHELL", token.as_str())
            .stdin(Stdio::null())
            .stdout(Stdio::piped());
        // The script ends the whole session: it must not be that of the test.
        ralphy_proc_util::session::own_session(&mut command);
        let mut leader = command.spawn().expect("the helper starts");
        let mut line = String::new();
        let printed = leader.stdout.take().expect("the output is a pipe");
        let read = BufReader::new(printed).read_line(&mut line);
        read.expect("the helper prints its job");
        let job = line.trim().parse().expect("a PID");
        Self { token, leader, job }
    }

    /// Whether the leader and its job run. A dead one that nobody collected does
    /// not.
    fn runs(&self) -> [bool; 2] {
        [self.leader.id(), self.job].map(|pid| {
            let stat = std::fs::read_to_string(format!("/proc/{pid}/stat"));
            stat.is_ok_and(|stat| !stat.contains(") Z "))
        })
    }

    /// The end of this shell by the engine, with only the programs of `path`.
    async fn end(&self, path: &str) -> Result<(), ShellStays> {
        let fake = Fake::new("docker", "1.44").with("--runs", path);
        let engine = fake.connect(&Limits::default()).await.expect("it connects");
        engine.end_shell(&"a".repeat(64), &self.token).await
    }
}

impl Drop for Shell {
    fn drop(&mut self) {
        ralphy_proc_util::kill_tree(&mut self.leader);
    }
}

#[tokio::test]
async fn the_cleanup_ends_only_the_shell_of_its_token() {
    let one = Shell::start(ShellToken::of([0x5a; 16]));
    let other = Shell::start(ShellToken::of([0x5b; 16]));
    assert_eq!([one.runs(), other.runs()], [[true; 2]; 2]);
    assert_eq!(one.end(USUAL).await, Ok(()));
    assert_eq!([one.runs(), other.runs()], [[false; 2], [true; 2]]);
    assert_eq!(other.end(USUAL).await, Ok(()));
    assert_eq!(other.runs(), [false; 2]);
}

#[tokio::test]
async fn a_cleanup_without_one_of_its_tools_is_no_success() {
    let shell = Shell::start(ShellToken::of([0x5c; 16]));
    for missing in ["cat", "grep", "sleep"] {
        let tools = tempfile::tempdir().expect("this test needs a temp dir");
        for tool in ["cat", "grep", "sleep"] {
            if tool != missing {
                let real = Path::new("/bin").join(tool);
                std::os::unix::fs::symlink(real, tools.path().join(tool)).expect("a link");
            }
        }
        let path = tools.path().to_str().expect("a temp path is text");
        assert_eq!(
            shell.end(path).await,
            Err(ShellStays::NoTool(None)),
            "{missing}"
        );
        assert_eq!(shell.runs(), [true; 2], "{missing}");
    }
    assert_eq!(shell.end(USUAL).await, Ok(()), "with all of them");
}
