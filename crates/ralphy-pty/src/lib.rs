//! `ralphy-pty` — shared PTY crate backed by `portable-pty`.
//!
//! It opens a child process inside a pseudo-terminal (`ConPTY` on Windows),
//! streams the TTY-rendered output, and feeds it input. This is the
//! load-bearing capability that replaces the ps1's "new console window" trick,
//! and the future home of the on-screen / Tauri terminal and supervised
//! sessions.
//!
//! It is a *shared* crate — consumed by adapters that drive an interactive CLI,
//! never by `ralphy-core`, which stays PTY-free by design (docs/adr/0002). The
//! public surface deliberately speaks only `std` traits ([`Read`]/[`Write`]) and
//! plain integers, so consumers never name `portable-pty` directly.

use std::ffi::OsString;
use std::io::{Read, Write};
use std::path::Path;

use anyhow::{Context, Result};
use portable_pty::{native_pty_system, CommandBuilder, MasterPty, PtySize};

mod batch;
mod debug;

use batch::{batch_refusal, may_run_through_cmd};

/// The bytes a console program emits to ask the terminal where the cursor is
/// (ANSI Device Status Report, `ESC [ 6 n`).
///
/// This matters on Windows: a freshly-spawned console program issues this query
/// during start-up and **blocks until the terminal answers**. A PTY consumer is
/// that terminal — if it never replies, the child hangs before running. Reply
/// with [`CURSOR_POSITION_REPLY`] when this sequence appears in the output.
pub const CURSOR_POSITION_REQUEST: &[u8] = b"\x1b[6n";

/// A canonical answer to [`CURSOR_POSITION_REQUEST`]: "cursor at row 1, col 1"
/// (`ESC [ 1 ; 1 R`). Write it back to the PTY so the child can proceed.
pub const CURSOR_POSITION_REPLY: &[u8] = b"\x1b[1;1R";

/// How a child is spawned inside a PTY: the program, its arguments, working
/// directory, environment additions, and the terminal's initial size.
///
/// Built fluently and consumed by [`PtySession::spawn`].
pub struct PtyCommand {
    program: OsString,
    args: Vec<OsString>,
    cwd: Option<OsString>,
    env: Vec<(OsString, OsString)>,
    env_remove: Vec<OsString>,
    rows: u16,
    cols: u16,
}

impl PtyCommand {
    /// Start a command for `program`, with a default 24×80 terminal.
    pub fn new(program: impl Into<OsString>) -> Self {
        Self {
            program: program.into(),
            args: Vec::new(),
            cwd: None,
            env: Vec::new(),
            env_remove: Vec::new(),
            rows: 24,
            cols: 80,
        }
    }

    /// Append one argument.
    #[must_use]
    pub fn arg(mut self, arg: impl Into<OsString>) -> Self {
        self.args.push(arg.into());
        self
    }

    /// Append several arguments.
    #[must_use]
    pub fn args<I, S>(mut self, args: I) -> Self
    where
        I: IntoIterator<Item = S>,
        S: Into<OsString>,
    {
        self.args.extend(args.into_iter().map(Into::into));
        self
    }

    /// Run the child in `dir`.
    #[must_use]
    pub fn cwd(mut self, dir: impl AsRef<Path>) -> Self {
        self.cwd = Some(dir.as_ref().as_os_str().to_owned());
        self
    }

    /// Set an environment variable for the child.
    #[must_use]
    pub fn env(mut self, key: impl Into<OsString>, val: impl Into<OsString>) -> Self {
        self.env.push((key.into(), val.into()));
        self
    }

    /// Unset an environment variable the child would otherwise INHERIT from this
    /// process. The child's base environment is a copy of ours, so a variable a
    /// caller must not pass on — one that speaks for the shell that launched us
    /// rather than for the terminal we are giving the child — can only be
    /// removed here. Applied before [`env`], so setting the same key afterwards
    /// wins.
    ///
    /// [`env`]: PtyCommand::env
    #[must_use]
    pub fn env_remove(mut self, key: impl Into<OsString>) -> Self {
        self.env_remove.push(key.into());
        self
    }

    /// Set the PTY's initial size in character cells.
    #[must_use]
    pub fn size(mut self, rows: u16, cols: u16) -> Self {
        self.rows = rows;
        self.cols = cols;
        self
    }
}

/// A child process running inside a live pseudo-terminal.
///
/// Hold the session to keep the PTY open: read output with [`reader`], send
/// input with [`write_all`] (or [`take_writer`] and write from another thread),
/// [`resize`] the window, and [`kill`]/[`wait`] the process tree. Dropping the
/// session closes the master and the writer it still holds.
///
/// The session is a raw PTY, not a terminal emulator: the consumer plays the
/// terminal. In particular it must answer queries the child makes — most
/// importantly the cursor-position request at start-up (see
/// [`CURSOR_POSITION_REQUEST`]), or the child blocks before it runs.
///
/// [`reader`]: PtySession::reader
/// [`write_all`]: PtySession::write_all
/// [`take_writer`]: PtySession::take_writer
/// [`resize`]: PtySession::resize
/// [`kill`]: PtySession::kill
/// [`wait`]: PtySession::wait
pub struct PtySession {
    master: Box<dyn MasterPty + Send>,
    child: Box<dyn portable_pty::Child + Send + Sync>,
    writer: Option<Box<dyn Write + Send>>,
}

impl PtySession {
    /// Open a PTY and spawn `cmd` inside it. The slave side is closed once the
    /// child holds it, so the master sees EOF when the child's tree exits.
    ///
    /// On Windows, a batch program (`.cmd`, `.bat`, or a bare name that may
    /// resolve to one) is refused, before any PTY is opened, when its command
    /// line would not reach it as text: an argument holds a character that
    /// cmd.exe reads as a command character, or the quotes around the program
    /// path would be removed.
    pub fn spawn(cmd: PtyCommand) -> Result<Self> {
        Self::spawn_with(cmd, None)
    }

    /// [`spawn`](PtySession::spawn) `cmd` through `launcher`: the PTY runs the
    /// launcher with `launcher_args`, `--`, then the program of `cmd` and its
    /// arguments. The batch refusal still reads the line of `cmd`.
    pub fn spawn_through(
        cmd: PtyCommand,
        launcher: impl Into<OsString>,
        launcher_args: Vec<OsString>,
    ) -> Result<Self> {
        Self::spawn_with(cmd, Some((launcher.into(), launcher_args)))
    }

    #[expect(
        clippy::unnecessary_debug_formatting,
        reason = "the errors quote the program as they did before the fields were taken apart"
    )]
    fn spawn_with(cmd: PtyCommand, launcher: Option<(OsString, Vec<OsString>)>) -> Result<Self> {
        let PtyCommand {
            program,
            args,
            cwd,
            env,
            env_remove,
            rows,
            cols,
        } = cmd;
        if cfg!(windows) && may_run_through_cmd(&program) {
            if let Some(reason) = batch_refusal(&program, &args) {
                anyhow::bail!("refusing to start {program:?}: {reason}");
            }
        }
        let size = PtySize {
            rows,
            cols,
            pixel_width: 0,
            pixel_height: 0,
        };
        let pair = native_pty_system()
            .openpty(size)
            .context("opening a pseudo-terminal")?;

        let mut builder = command_builder(launcher, &program, &args);
        if let Some(dir) = cwd {
            builder.cwd(dir);
        }
        for k in env_remove {
            builder.env_remove(k);
        }
        for (k, v) in env {
            builder.env(k, v);
        }

        let child = pair
            .slave
            .spawn_command(builder)
            .with_context(|| format!("spawning {program:?} in the PTY"))?;
        // Drop the slave handle: with the child as the only holder, the master
        // reader gets a clean EOF when the process tree finishes.
        drop(pair.slave);

        let writer = pair
            .master
            .take_writer()
            .context("taking the PTY input writer")?;

        Ok(Self {
            master: pair.master,
            child,
            writer: Some(writer),
        })
    }

    /// A fresh reader over the master output. Reading blocks until bytes arrive
    /// and returns 0 (EOF) once the child tree exits; drain it on its own
    /// thread to capture TTY-rendered output without deadlocking on input.
    pub fn reader(&self) -> Result<Box<dyn Read + Send>> {
        self.master
            .try_clone_reader()
            .context("cloning the PTY output reader")
    }

    /// The master output as chunks on a channel, filled by a background thread
    /// that ends at EOF or when the receiver is dropped. The caller polls the
    /// receiver without blocking on the PTY.
    pub fn output_channel(&self) -> Result<std::sync::mpsc::Receiver<Vec<u8>>> {
        let mut reader = self.reader()?;
        let (tx, rx) = std::sync::mpsc::channel::<Vec<u8>>();
        std::thread::spawn(move || {
            let mut buf = [0u8; 4096];
            while let Ok(n) = reader.read(&mut buf) {
                if n == 0 || tx.send(buf[..n].to_vec()).is_err() {
                    break;
                }
            }
        });
        Ok(rx)
    }

    /// Send raw bytes to the child as terminal input (include `\r` to submit a
    /// line, as a real terminal would).
    /// Fails once [`take_writer`](PtySession::take_writer) took the writer.
    pub fn write_all(&mut self, bytes: &[u8]) -> Result<()> {
        let Some(writer) = self.writer.as_mut() else {
            anyhow::bail!("the PTY input writer was taken");
        };
        writer.write_all(bytes).context("writing to the PTY")?;
        writer.flush().context("flushing PTY input")
    }

    /// Take the input writer, once, so input can be written from a thread that
    /// does not hold the session: a write blocks while the child does not read
    /// its input. After this, [`write_all`](PtySession::write_all) fails, and
    /// the caller owns flushing. `None` on a second call.
    pub fn take_writer(&mut self) -> Option<Box<dyn Write + Send>> {
        self.writer.take()
    }

    /// Resize the terminal window, in character cells.
    pub fn resize(&self, rows: u16, cols: u16) -> Result<()> {
        self.master
            .resize(PtySize {
                rows,
                cols,
                pixel_width: 0,
                pixel_height: 0,
            })
            .context("resizing the PTY")
    }

    /// Terminate the child process tree.
    pub fn kill(&mut self) -> Result<()> {
        self.child.kill().context("killing the PTY child")
    }

    /// The child's OS process id, if it is still known. `kill` signals only this
    /// direct child; a consumer that must reach a whole tree (a child that spawned
    /// its own helpers) uses this pid with a platform tree-kill.
    pub fn process_id(&self) -> Option<u32> {
        self.child.process_id()
    }

    /// Block until the child exits and report how it ended.
    pub fn wait(&mut self) -> Result<PtyExit> {
        let status = self.child.wait().context("waiting on the PTY child")?;
        Ok(PtyExit {
            success: status.success(),
            code: status.exit_code(),
        })
    }

    /// Report the exit if the child has already finished, without blocking.
    pub fn try_wait(&mut self) -> Result<Option<PtyExit>> {
        let status = self.child.try_wait().context("polling the PTY child")?;
        Ok(status.map(|s| PtyExit {
            success: s.success(),
            code: s.exit_code(),
        }))
    }
}

/// The builder that starts `program` with `args`, directly or through a launcher.
fn command_builder(
    launcher: Option<(OsString, Vec<OsString>)>,
    program: &OsString,
    args: &[OsString],
) -> CommandBuilder {
    let Some((launcher, launcher_args)) = launcher else {
        let mut builder = CommandBuilder::new(program);
        builder.args(args);
        return builder;
    };
    let mut builder = CommandBuilder::new(launcher);
    builder.args(&launcher_args);
    builder.arg("--");
    builder.arg(program);
    builder.args(args);
    builder
}

/// How a PTY child finished.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct PtyExit {
    /// Whether the process reported success (exit code 0 on most platforms).
    pub success: bool,
    /// The raw exit code.
    pub code: u32,
}

#[cfg(test)]
#[cfg(windows)]
mod tests {
    use super::*;

    /// The launcher is a native program; the refusal still reads the agent's line.
    #[test]
    fn a_wrapped_batch_command_is_refused_on_its_inner_line() {
        let cmd = PtyCommand::new("agent.cmd").arg("R&D");
        let launcher_args = vec!["console-launcher".into()];
        let Err(error) = PtySession::spawn_through(cmd, "ralphy.exe", launcher_args) else {
            panic!("a batch agent with `&` in an argument started");
        };
        assert!(
            format!("{error:#}").contains("refusing to start \"agent.cmd\""),
            "{error:#}"
        );
    }
}

/// Proof for #1459, never merged: `clippy::ptr_arg` only on Windows.
#[cfg(windows)]
pub fn proof_1459(bytes: &Vec<u8>) -> usize {
    bytes.len()
}
