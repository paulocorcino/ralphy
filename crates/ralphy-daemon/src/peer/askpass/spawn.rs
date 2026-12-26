//! The start of a program that asks this process for a secret.

use std::io;
use std::process::{Child, Command};

use ralphy_proc_util::session::{spawn_in_own_session, WaitedSession};

/// Start `cmd`, an `ssh` or `ssh-keygen` that the caller waits for, with the
/// askpass environment `env`. An OpenSSH older than 8.4 asks the terminal when
/// it has one (measured 2026-12-25 on 8.2), so a program that asks starts in a
/// session with no terminal. With an empty `env` it asks nothing and stays in
/// ours. Keep the second value until the wait ends.
pub fn spawn_waited(
    cmd: &mut Command,
    env: &[(String, String)],
) -> io::Result<(Child, Option<WaitedSession>)> {
    if env.is_empty() {
        return Ok((cmd.spawn()?, None));
    }
    cmd.envs(env.iter().map(|(name, value)| (name, value)));
    spawn_in_own_session(cmd).map(|(child, session)| (child, Some(session)))
}
