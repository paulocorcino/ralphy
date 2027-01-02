//! Test helper child of `tests/orphans.rs`. Only Linux has a subreaper.
//!
//! - `daemon <case>`: stands in for a daemon. It becomes a subreaper, starts a
//!   console, looks for ended orphans and prints what it finds.
//! - `console`: leads a session. It starts a `detached` process, which leads
//!   a session of its own, and a `middle` process, then prints their pids.
//! - `middle`: starts one orphan that ends at once and one that stays, and ends.
//! - `ended` exits with code 7; `stays` and `detached` live for 60 seconds.

fn main() -> std::process::ExitCode {
    #[cfg(target_os = "linux")]
    return linux::main();
    #[cfg(not(target_os = "linux"))]
    std::process::ExitCode::FAILURE
}

#[cfg(target_os = "linux")]
mod linux {
    use std::io::{self, BufRead, BufReader, Write};
    use std::process::{Child, Command, ExitCode, Stdio};
    use std::time::{Duration, Instant};

    use ralphy_proc_util::container::{become_subreaper, OrphanReaper, ProcessGroup};
    use ralphy_proc_util::own_session;

    const LIFETIME: Duration = Duration::from_secs(60);
    /// How long the daemon waits for a process to end or to go.
    const LIMIT: Duration = Duration::from_secs(10);

    pub(super) fn main() -> ExitCode {
        let args: Vec<String> = std::env::args().skip(1).collect();
        let args: Vec<&str> = args.iter().map(String::as_str).collect();
        let done = match args.as_slice() {
            ["daemon", "orphans"] => orphans(),
            ["daemon", "detached"] => detached(),
            ["daemon", "own"] => own_children(),
            ["console"] => console(),
            ["middle"] => middle(),
            ["ended"] => return ExitCode::from(7),
            _ => {
                std::thread::sleep(LIFETIME);
                Ok(())
            }
        };
        done.map_or(ExitCode::FAILURE, |()| ExitCode::SUCCESS)
    }

    fn orphans() -> io::Result<()> {
        become_subreaper()?;
        let mut reaper = OrphanReaper::default();
        let mut console = Console::start()?;
        say(
            "ended while open",
            reap_until_gone(&mut reaper, console.ended)?,
        )?;
        say("still runs", state(console.stays).is_some())?;
        console.end()?;
        say(
            "ended by the close",
            reap_until_gone(&mut reaper, console.stays)?,
        )
    }

    fn detached() -> io::Result<()> {
        become_subreaper()?;
        let mut reaper = OrphanReaper::default();
        let mut console = Console::start()?;
        // The daemon looks while the console still holds its child.
        reaper.reap()?;
        console.end()?;
        say("detached", reap_until_gone(&mut reaper, console.detached)?)
    }

    /// Two children of the daemon end before it looks, and nobody waited for them.
    fn own_children() -> io::Result<()> {
        become_subreaper()?;
        let mut reaper = OrphanReaper::default();
        let mut plain = helper("ended")?.spawn()?;
        let mut leads = helper("ended")?;
        own_session(&mut leads);
        let mut leads = leads.spawn()?;
        let ended = |child: &Child| wait_until(|| state(child.id()) == Some('Z'));
        say("both ended", ended(&plain) && ended(&leads))?;
        let mut console = Console::start()?;
        say("orphan", reap_until_gone(&mut reaper, console.ended)?)?;
        console.end()?;
        say("plain", plain.wait().ok().and_then(|s| s.code()))?;
        say("leads a session", leads.wait().ok().and_then(|s| s.code()))
    }

    struct Console {
        child: Child,
        group: ProcessGroup,
        detached: u32,
        ended: u32,
        stays: u32,
    }

    impl Console {
        fn start() -> io::Result<Self> {
            let mut cmd = helper("console")?;
            own_session(&mut cmd);
            let mut child = cmd.stdout(Stdio::piped()).spawn()?;
            let out = child.stdout.take().ok_or(io::ErrorKind::BrokenPipe)?;
            let pids: Vec<u32> = BufReader::new(out)
                .lines()
                .take(3)
                .map(|line| line?.parse().map_err(io::Error::other))
                .collect::<io::Result<_>>()?;
            let &[detached, ended, stays] = pids.as_slice() else {
                return Err(io::ErrorKind::UnexpectedEof.into());
            };
            Ok(Self {
                group: ProcessGroup::new(child.id()),
                child,
                detached,
                ended,
                stays,
            })
        }

        /// Ends the console, then the process that left its session.
        fn end(&mut self) -> io::Result<()> {
            self.group.end()?;
            self.child.wait()?;
            ProcessGroup::new(self.detached).end()
        }
    }

    fn console() -> io::Result<()> {
        let mut detached = helper("detached")?;
        own_session(&mut detached);
        let mut detached = detached.spawn()?;
        writeln!(io::stdout(), "{}", detached.id())?;
        helper("middle")?.stdout(Stdio::inherit()).status()?;
        detached.wait().map(drop)
    }

    fn middle() -> io::Result<()> {
        for role in ["ended", "stays"] {
            let orphan = helper(role)?.spawn()?;
            writeln!(io::stdout(), "{}", orphan.id())?;
        }
        Ok(())
    }

    fn helper(role: &str) -> io::Result<Command> {
        let mut cmd = Command::new(std::env::current_exe()?);
        cmd.arg(role).stdin(Stdio::null()).stdout(Stdio::null());
        Ok(cmd)
    }

    fn reap_until_gone(reaper: &mut OrphanReaper, pid: u32) -> io::Result<bool> {
        let deadline = Instant::now() + LIMIT;
        while state(pid).is_some() && Instant::now() < deadline {
            reaper.reap()?;
            std::thread::sleep(Duration::from_millis(20));
        }
        Ok(state(pid).is_none())
    }

    fn wait_until(mut done: impl FnMut() -> bool) -> bool {
        let deadline = Instant::now() + LIMIT;
        while !done() && Instant::now() < deadline {
            std::thread::sleep(Duration::from_millis(20));
        }
        done()
    }

    /// The state letter of `pid` in the process table, or `None` when it is gone.
    fn state(pid: u32) -> Option<char> {
        let stat = std::fs::read_to_string(format!("/proc/{pid}/stat")).ok()?;
        stat.rsplit_once(')')?.1.trim_start().chars().next()
    }

    fn say(what: &str, found: impl std::fmt::Debug) -> io::Result<()> {
        writeln!(io::stdout(), "{what}: {found:?}")
    }
}
