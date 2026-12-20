//! `ralphy console-launcher`: the first process of a console. It enters the
//! console's container, and only then starts the agent, so every process the
//! agent starts is born inside the container (ADR-0088 D3).

use std::ffi::OsString;
use std::path::PathBuf;
use std::process::ExitCode;

use anyhow::Context as _;
use ralphy_proc_util::container;

/// The exit code when the launcher cannot enter its container.
const CANNOT_ENTER: u8 = 125;
/// The exit code when the command cannot be started.
const CANNOT_START: u8 = 127;

// No `///` summary: the daemon starts this command, and `--help` lists only
// the hidden commands that have one.
#[derive(clap::Args, Debug)]
pub(crate) struct ConsoleLauncherArgs {
    // The named event the daemon sets once this process is in the console's
    // job (Windows).
    #[arg(long, value_name = "NAME")]
    wait_event: Option<String>,
    // The cgroup leaf this process enters before it starts the command.
    #[arg(long, value_name = "DIR")]
    cgroup: Option<PathBuf>,
    // The agent's program and its arguments, after `--`.
    #[arg(last = true, required = true)]
    command: Vec<OsString>,
}

pub(crate) fn run(args: &ConsoleLauncherArgs) -> ExitCode {
    if let Err(e) = enter(args) {
        eoutln!("ralphy console-launcher: {e:#}");
        return ExitCode::from(CANNOT_ENTER);
    }
    let Some((program, rest)) = args.command.split_first() else {
        eoutln!("ralphy console-launcher: no command to start");
        return ExitCode::from(CANNOT_START);
    };
    start(program, rest)
}

/// Enters the container the arguments name; an error means the agent must not start.
fn enter(args: &ConsoleLauncherArgs) -> anyhow::Result<()> {
    keep_alive_on_ctrl_c()?;
    if let Some(leaf) = &args.cgroup {
        container::enter(leaf, std::process::id())
            .with_context(|| format!("entering the cgroup {}", leaf.display()))?;
    }
    if let Some(name) = &args.wait_event {
        wait_for_job(name)?;
    }
    Ok(())
}

/// The agent's handler, not this launcher, answers Ctrl+C.
#[cfg(windows)]
fn keep_alive_on_ctrl_c() -> anyhow::Result<()> {
    container::ignore_ctrl_c().context("keeping the launcher alive on Ctrl+C")
}

#[cfg(not(windows))]
#[expect(clippy::unnecessary_wraps, reason = "the Windows arm can fail")]
fn keep_alive_on_ctrl_c() -> anyhow::Result<()> {
    Ok(())
}

#[cfg(windows)]
fn wait_for_job(name: &str) -> anyhow::Result<()> {
    const READY_WAIT: std::time::Duration = std::time::Duration::from_secs(10);
    container::wait_ready(name, READY_WAIT).context("waiting to be put in the console's job")
}

#[cfg(not(windows))]
fn wait_for_job(_name: &str) -> anyhow::Result<()> {
    anyhow::bail!("--wait-event is for Windows only")
}

/// Replaces this process with the command; returns only when that fails.
#[cfg(unix)]
fn start(program: &OsString, args: &[OsString]) -> ExitCode {
    use std::os::unix::process::CommandExt as _;
    let error = std::process::Command::new(program).args(args).exec();
    eoutln!(
        "ralphy console-launcher: starting {}: {error}",
        program.to_string_lossy()
    );
    ExitCode::from(CANNOT_START)
}

/// Starts the command, waits for it, and exits with its exit code.
#[cfg(windows)]
fn start(program: &OsString, args: &[OsString]) -> ExitCode {
    let resolved = resolve(program);
    match std::process::Command::new(&resolved).args(args).status() {
        Ok(status) => exit_with(status.code().unwrap_or(1)),
        Err(error) => {
            eoutln!(
                "ralphy console-launcher: starting {}: {error}",
                resolved.display()
            );
            ExitCode::from(CANNOT_START)
        }
    }
}

/// A bare name searched on `PATH` with `PATHEXT`: `std::process::Command` on
/// Windows finds only a `.exe`, and an agent may be an npm `.cmd` shim.
#[cfg(windows)]
fn resolve(program: &OsString) -> PathBuf {
    let path = PathBuf::from(program);
    if path.components().count() != 1 {
        return path;
    }
    ralphy_proc_util::find_program(
        &program.to_string_lossy(),
        std::env::var_os("PATH"),
        std::env::var_os("PATHEXT"),
    )
    .unwrap_or(path)
}

/// Exits with the agent's code, which on Windows is 32 bits.
#[cfg(windows)]
#[expect(
    clippy::exit,
    clippy::disallowed_methods,
    reason = "`ExitCode` holds only 8 bits; the agent has ended and this process \
              holds nothing that needs a drop"
)]
fn exit_with(code: i32) -> ! {
    std::process::exit(code)
}
