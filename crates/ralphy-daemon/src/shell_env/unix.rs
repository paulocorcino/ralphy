//! Run the operator's login interactive shell and read the environment it ends with.

use std::ffi::{CStr, OsString};
use std::io::Read;
use std::os::fd::AsRawFd;
use std::os::unix::ffi::OsStringExt;
use std::path::{Path, PathBuf};
use std::process::{Child, ChildStdout, Command, ExitStatus, Stdio};
use std::time::{Duration, Instant};

use super::{parse_env, ResolveError, Resolved, RESOLVING_ENV};

/// One resolve: the shell to run, the program that prints the environment
/// (`<program> daemon shell-env`), and how long the shell may take.
#[derive(Debug, Clone)]
pub struct LoginShell {
    pub shell: PathBuf,
    pub program: PathBuf,
    /// The `HOME` the shell reads its profile from; `None` keeps the daemon's.
    pub home: Option<PathBuf>,
    pub timeout: Duration,
}

/// The operator's login shell: `$SHELL`, else the shell of the user database.
pub fn login_shell_path() -> Option<PathBuf> {
    std::env::var_os("SHELL")
        .filter(|s| !s.is_empty())
        .map(PathBuf::from)
        .or_else(user_database_shell)
}

#[expect(unsafe_code, reason = "FFI: libc::getuid and libc::getpwuid_r")]
fn user_database_shell() -> Option<PathBuf> {
    let mut buf: Vec<libc::c_char> = vec![0; 16 * 1024];
    // SAFETY: an all-zero `passwd` is a valid value of a plain C struct.
    let mut pwd: libc::passwd = unsafe { std::mem::zeroed() };
    let mut found: *mut libc::passwd = std::ptr::null_mut();
    // SAFETY: every pointer is to live memory of the size passed; `getuid` cannot fail.
    let rc = unsafe {
        libc::getpwuid_r(
            libc::getuid(),
            &raw mut pwd,
            buf.as_mut_ptr(),
            buf.len(),
            &raw mut found,
        )
    };
    if rc != 0 || found.is_null() || pwd.pw_shell.is_null() {
        return None;
    }
    // SAFETY: on success `pw_shell` points to a NUL-terminated string inside `buf`.
    let bytes = unsafe { CStr::from_ptr(pwd.pw_shell) }.to_bytes().to_vec();
    (!bytes.is_empty()).then(|| PathBuf::from(OsString::from_vec(bytes)))
}

/// Run `<shell> -l -i -c '<program> daemon shell-env'` and read what it prints.
/// Once the environment is read, or past the timeout, the shell's whole process
/// group is killed. Nothing the shell prints is logged: a profile may print secrets.
pub fn resolve_login_shell(req: &LoginShell) -> Result<Resolved, ResolveError> {
    let deadline = Instant::now() + req.timeout;
    let mut child = spawn_shell(req)?;
    let Some(mut stdout) = child.stdout.take() else {
        ralphy_proc_util::kill_tree(&mut child);
        return Err(ResolveError::ShellFailed("no output pipe".into()));
    };
    match read_until(&mut stdout, deadline) {
        Ok(Output::Env(vars)) => {
            ralphy_proc_util::kill_tree(&mut child);
            Ok(Resolved { vars })
        }
        Ok(Output::Closed(bytes)) => {
            let status = wait_until(&mut child, deadline)?;
            finish(status, &bytes)
        }
        Err(e) => {
            ralphy_proc_util::kill_tree(&mut child);
            Err(e)
        }
    }
}

/// How reading the shell's output ended.
enum Output {
    /// The environment between the markers is complete.
    Env(Vec<(String, String)>),
    /// The shell closed its output first.
    Closed(Vec<u8>),
}

/// Read on this thread until the environment parses, the output closes, or
/// `deadline`: a process that left the group and holds the pipe keeps no thread.
fn read_until(stdout: &mut ChildStdout, deadline: Instant) -> Result<Output, ResolveError> {
    let mut bytes = Vec::new();
    let mut chunk = [0_u8; 8192];
    loop {
        let left = deadline.saturating_duration_since(Instant::now());
        if left.is_zero() {
            return Err(ResolveError::Timeout);
        }
        if !readable(stdout, left) {
            continue;
        }
        let n = stdout
            .read(&mut chunk)
            .map_err(|e| ResolveError::ShellFailed(format!("read the output: {e}")))?;
        if n == 0 {
            return Ok(Output::Closed(bytes));
        }
        bytes.extend_from_slice(&chunk[..n]);
        if let Ok(vars) = parse_env(&String::from_utf8_lossy(&bytes)) {
            return Ok(Output::Env(vars));
        }
    }
}

/// Wait at most `left` for `stdout` to have bytes or an end; `false` on a
/// timeout or a signal, which the caller's loop retries until its deadline.
#[expect(unsafe_code, reason = "FFI: libc::poll on the shell's output pipe")]
fn readable(stdout: &ChildStdout, left: Duration) -> bool {
    let mut fd = libc::pollfd {
        fd: stdout.as_raw_fd(),
        events: libc::POLLIN,
        revents: 0,
    };
    let ms = libc::c_int::try_from(left.as_millis()).unwrap_or(libc::c_int::MAX);
    // SAFETY: one `pollfd` that lives for the whole call.
    unsafe { libc::poll(&raw mut fd, 1, ms.max(1)) > 0 }
}

/// Wait for the shell until `deadline`; a shell that closed its output and
/// stays alive is killed with its group.
fn wait_until(child: &mut Child, deadline: Instant) -> Result<ExitStatus, ResolveError> {
    loop {
        match child.try_wait() {
            Ok(Some(status)) => return Ok(status),
            Ok(None) if Instant::now() < deadline => {
                std::thread::sleep(Duration::from_millis(20));
            }
            Ok(None) => {
                ralphy_proc_util::kill_tree(child);
                return Err(ResolveError::Timeout);
            }
            Err(e) => return Err(fail(child, format!("wait for the shell: {e}"))),
        }
    }
}

fn spawn_shell(req: &LoginShell) -> Result<Child, ResolveError> {
    let script = format!("{} daemon shell-env", quote(&req.program));
    let mut cmd = Command::new(&req.shell);
    cmd.args(["-l", "-i", "-c", &script])
        .env(RESOLVING_ENV, "1")
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::null());
    crate::child_env::remove_secrets(&mut cmd);
    if let Some(home) = &req.home {
        cmd.env("HOME", home);
    }
    new_session(&mut cmd);
    cmd.spawn().map_err(|e| {
        use std::io::ErrorKind::{NotFound, PermissionDenied};
        if matches!(e.kind(), NotFound | PermissionDenied) {
            ResolveError::NoShell
        } else {
            ResolveError::ShellFailed(format!("start {}: {e}", req.shell.display()))
        }
    })
}

/// Start the shell in a new session: it then leads its own process group, which
/// `kill_tree` ends, and has no terminal. An interactive bash in a background
/// group of the daemon's terminal is stopped by `SIGTTOU` (bash 5.1, WSL).
#[expect(unsafe_code, reason = "FFI: libc::setsid between fork and exec")]
fn new_session(cmd: &mut Command) {
    use std::os::unix::process::CommandExt;
    // SAFETY: `setsid` is async-signal-safe and touches no memory of the parent.
    unsafe {
        cmd.pre_exec(|| {
            if libc::setsid() == -1 {
                return Err(std::io::Error::last_os_error());
            }
            Ok(())
        });
    }
}

fn fail(child: &mut Child, cause: String) -> ResolveError {
    ralphy_proc_util::kill_tree(child);
    ResolveError::ShellFailed(cause)
}

fn finish(status: ExitStatus, bytes: &[u8]) -> Result<Resolved, ResolveError> {
    if let Ok(vars) = parse_env(&String::from_utf8_lossy(bytes)) {
        return Ok(Resolved { vars });
    }
    if status.success() {
        Err(ResolveError::NoMarkers)
    } else {
        Err(ResolveError::ShellFailed(format!(
            "the shell exited with {status}"
        )))
    }
}

/// POSIX single quotes, which bash, zsh and fish read the same way for a path
/// with no `'` or `\`.
fn quote(path: &Path) -> String {
    format!("'{}'", path.to_string_lossy().replace('\'', r"'\''"))
}
