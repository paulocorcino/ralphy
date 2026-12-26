//! A child in a new session. It has no controlling terminal, so it cannot ask
//! its question there, and a Ctrl+C in the terminal does not reach it: the
//! process that waits for such a child ends it on a stop signal.

use std::io;
use std::process::{Child, Command};

/// Start `cmd`'s child in a new session (Unix): it leads its own process group,
/// which [`crate::kill_tree`] ends. A no-op elsewhere. Call it before `spawn`,
/// and never with [`crate::own_process_group`]: the leader of a group cannot
/// make a session.
#[cfg_attr(
    unix,
    expect(unsafe_code, reason = "FFI: libc::setsid between fork and exec")
)]
pub fn own_session(cmd: &mut Command) {
    #[cfg(unix)]
    {
        use std::os::unix::process::CommandExt;
        // SAFETY: `setsid` is async-signal-safe and touches no memory of the parent.
        unsafe {
            cmd.pre_exec(|| {
                if libc::setsid() == -1 {
                    return Err(io::Error::last_os_error());
                }
                Ok(())
            });
        }
    }
    #[cfg(not(unix))]
    let _: &mut Command = cmd;
}

/// While this lives, a stop signal of this process ends the child's session
/// too, once [`end_sessions_on_stop`] was called. Drop it after the wait.
#[derive(Debug)]
pub struct WaitedSession(());

impl Drop for WaitedSession {
    fn drop(&mut self) {
        #[cfg(unix)]
        unix::forget();
    }
}

/// Spawn `cmd` in a new session, for a caller that waits for it. The stop
/// signal knows one such child at a time, the last one.
pub fn spawn_in_own_session(cmd: &mut Command) -> io::Result<(Child, WaitedSession)> {
    own_session(cmd);
    #[cfg(unix)]
    unix::starting();
    // Dropped with an error of the spawn, which leaves no child to end.
    let session = WaitedSession(());
    let child = cmd.spawn()?;
    #[cfg(unix)]
    unix::started(child.id());
    Ok((child, session))
}

/// Make SIGINT, SIGTERM and SIGHUP end the child of [`spawn_in_own_session`],
/// then this process as before. A no-op on Windows, where the child shares the
/// console. Not with [`crate::stop_signal::install`]: the last call wins.
pub fn end_sessions_on_stop() -> io::Result<()> {
    #[cfg(unix)]
    unix::install()?;
    Ok(())
}

#[cfg(unix)]
mod unix {
    use std::sync::atomic::{AtomicI32, Ordering};

    const NONE: i32 = 0;
    const STARTING: i32 = -1;

    /// The leader of the session to end, or one of the two states above.
    static LEADER: AtomicI32 = AtomicI32::new(NONE);
    /// The signal that came while the child started.
    static PENDING: AtomicI32 = AtomicI32::new(0);

    pub(super) fn starting() {
        LEADER.store(STARTING, Ordering::SeqCst);
    }

    pub(super) fn started(pid: u32) {
        LEADER.store(pid.cast_signed(), Ordering::SeqCst);
        end_if_pending();
    }

    pub(super) fn forget() {
        LEADER.store(NONE, Ordering::SeqCst);
        end_if_pending();
    }

    fn end_if_pending() {
        let signal = PENDING.swap(0, Ordering::SeqCst);
        if signal != 0 {
            end_with(signal);
        }
    }

    /// Runs in signal context: atomics and async-signal-safe calls only.
    extern "C" fn on_signal(signal: libc::c_int) {
        if LEADER.load(Ordering::SeqCst) == STARTING {
            PENDING.store(signal, Ordering::SeqCst);
            // The child can have started on another thread before that store.
            if LEADER.load(Ordering::SeqCst) != STARTING {
                end_if_pending();
            }
        } else {
            end_with(signal);
        }
    }

    #[expect(unsafe_code, reason = "FFI: kill, signal and raise")]
    fn end_with(signal: libc::c_int) {
        let leader = LEADER.load(Ordering::SeqCst);
        // SAFETY: the three calls are async-signal-safe and take plain integers.
        // A leader of 1 is refused: `kill(-1, ...)` signals every process. In
        // the handler the signal stays blocked until it returns; then the
        // default action ends this process.
        unsafe {
            if leader > 1 {
                libc::kill(-leader, libc::SIGTERM);
            }
            libc::signal(signal, libc::SIG_DFL);
            libc::raise(signal);
        }
    }

    pub(super) fn install() -> std::io::Result<()> {
        crate::stop_signal::handle(on_signal)
    }
}
