//! `daemon.pid` — which process is serving, what it is running, and how it was
//! invoked, so `ralphy daemon restart` can end *that* daemon and bring back the
//! same one (ADR-0056 §8).
//!
//! Three things are recorded, and each earns its place. The **pid** names the
//! process. The **exe** is what makes the pid trustworthy: the file outlives a
//! crash, a `kill -9` and a reboot, after which the number is very likely alive
//! again as something else, so a reader that checked only liveness would end an
//! unrelated process tree. The **argv** is what makes the restart faithful: a
//! daemon started with `--port 8080` that came back on the default would be a
//! different daemon at a URL nobody has open.
//!
//! The format is one `key=value` per line, and it is read tolerantly: a file
//! written by an older build (a bare pid, then arguments) still yields its pid,
//! but carries no exe — and a caller that cannot prove identity must refuse to
//! kill rather than guess.
//!
//! Pure, sync and path-explicit like every other store module: tests pass a temp
//! path and never mutate the process-global env.

use std::path::{Path, PathBuf};

use anyhow::{Context, Result};

/// The `daemon.pid` path inside `dir`.
pub fn pid_path_in(dir: &Path) -> PathBuf {
    dir.join("daemon.pid")
}

/// The production path of `daemon.pid`, alongside the rest of the daemon store.
pub fn pid_path() -> Result<PathBuf> {
    Ok(pid_path_in(&crate::auth::store_dir()?))
}

/// Record this process as the serving daemon: its pid, the program it is
/// running, and the arguments it was given.
pub fn write_in(dir: &Path, pid: u32, exe: &Path, args: &[String]) -> Result<()> {
    std::fs::create_dir_all(dir).with_context(|| format!("creating {}", dir.display()))?;
    let path = pid_path_in(dir);
    let mut body = format!("pid={pid}\nexe={}\n", exe.display());
    for arg in args {
        body.push_str("arg=");
        body.push_str(arg);
        body.push('\n');
    }
    std::fs::write(&path, body).with_context(|| format!("writing {}", path.display()))
}

/// Forget the recorded daemon. Absent is the same as removed — an already-clean
/// store is not an error.
pub fn clear_in(dir: &Path) {
    let path = pid_path_in(dir);
    if let Err(e) = std::fs::remove_file(&path) {
        if e.kind() != std::io::ErrorKind::NotFound {
            tracing::warn!(
                path = %path.display(),
                error = %e,
                "could not clear the daemon pid file"
            );
        }
    }
}

/// Forget the recorded daemon only while the file still names `pid`. Another
/// daemon may have recorded itself since: when launchd relaunches its agent
/// during a restart, the new daemon writes its pid while the old one is still
/// exiting, and a plain removal then erased the only record of the daemon that
/// serves. Measured on macOS 12.7.6, 2026-09-30.
pub fn clear_own_in(dir: &Path, pid: u32) {
    if read_in(dir) == Some(pid) {
        clear_in(dir);
    }
}

/// The lock file whose holder owns the store.
pub fn lock_path_in(dir: &Path) -> PathBuf {
    dir.join("daemon.lock")
}

/// Take the store `dir` for this process: an exclusive lock on its lock file,
/// held while the returned file is open. The OS releases it when the process
/// ends, so a crash leaves no stale lock.
pub fn own_store(dir: &Path) -> Result<std::fs::File> {
    exclusive(&lock_path_in(dir))?
        .with_context(|| format!("another daemon already runs on the store {}", dir.display()))
}

/// An exclusive lock on the file at `path`, held while the returned file is open; `None` when
/// another process holds it.
pub(crate) fn exclusive(path: &Path) -> Result<Option<std::fs::File>> {
    if let Some(dir) = path.parent() {
        std::fs::create_dir_all(dir).with_context(|| format!("creating {}", dir.display()))?;
    }
    let file = std::fs::OpenOptions::new()
        .create(true)
        .truncate(false)
        .write(true)
        .open(path)
        .with_context(|| format!("opening {}", path.display()))?;
    match file.try_lock() {
        Ok(()) => Ok(Some(file)),
        Err(std::fs::TryLockError::WouldBlock) => Ok(None),
        Err(std::fs::TryLockError::Error(e)) => {
            Err(e).with_context(|| format!("locking {}", path.display()))
        }
    }
}

fn read_lines(dir: &Path) -> Vec<String> {
    std::fs::read_to_string(pid_path_in(dir))
        .map_or_default(|text| text.lines().map(str::to_owned).collect())
}

/// The pid a daemon last recorded, or `None` when there is no readable one.
/// Nothing here decides whether it is alive or whether it is ours.
pub fn read_in(dir: &Path) -> Option<u32> {
    let lines = read_lines(dir);
    let first = lines.first()?;
    // A file from an older build opens with a bare number.
    first
        .strip_prefix("pid=")
        .unwrap_or(first)
        .trim()
        .parse()
        .ok()
}

/// The program that daemon was running, when the file records one. `None` for a
/// file written by an older build — which a caller must read as "identity
/// unknown", never as a match.
pub fn read_exe_in(dir: &Path) -> Option<PathBuf> {
    read_lines(dir)
        .iter()
        .find_map(|line| line.strip_prefix("exe=").map(PathBuf::from))
}

/// The arguments that daemon was given. Empty when the file records none.
pub fn read_args_in(dir: &Path) -> Vec<String> {
    let lines = read_lines(dir);
    if read_in(dir).is_none() {
        // The first line is not a pid: nothing in this file is trustworthy.
        return Vec::new();
    }
    if lines.iter().any(|l| l.starts_with("arg=")) {
        return lines
            .iter()
            .filter_map(|l| l.strip_prefix("arg=").map(str::to_owned))
            .collect();
    }
    // Older build: a bare pid, then one argument per line.
    lines
        .iter()
        .skip(1)
        .map(|l| l.trim())
        .filter(|l| !l.is_empty())
        .map(str::to_owned)
        .collect()
}

/// The value of `flag` in recorded arguments: `--flag value` or `--flag=value`.
pub fn flag_value<'a>(args: &'a [String], flag: &str) -> Option<&'a str> {
    let mut args = args.iter();
    while let Some(arg) = args.next() {
        if arg == flag {
            return args.next().map(String::as_str);
        }
        if let Some(value) = arg.strip_prefix(flag).and_then(|v| v.strip_prefix('=')) {
            return Some(value);
        }
    }
    None
}

#[cfg(test)]
mod tests {
    use super::*;

    fn scratch(tag: &str) -> PathBuf {
        let dir = std::env::temp_dir().join(format!("ralphy-pidfile-{}-{tag}", std::process::id()));
        remove_scratch(&dir);
        dir
    }

    fn remove_scratch(dir: &Path) {
        // The scratch directory may be absent, and a failed cleanup is no test failure.
        match std::fs::remove_dir_all(dir) {
            Ok(()) | Err(_) => {}
        }
    }

    #[test]
    fn a_daemon_forgets_only_its_own_record() {
        let dir = scratch("own");
        let exe = PathBuf::from("/opt/ralphy/ralphy");
        write_in(&dir, 3307, &exe, &[]).expect("write");
        clear_own_in(&dir, 3136);
        assert_eq!(read_in(&dir), Some(3307), "another daemon's record stays");
        clear_own_in(&dir, 3307);
        assert_eq!(read_in(&dir), None);
        clear_own_in(&dir, 3307);
        remove_scratch(&dir);
    }

    #[test]
    fn a_recorded_daemon_reads_back_whole() {
        let dir = scratch("roundtrip");
        let args = vec!["daemon".to_owned(), "--port".to_owned(), "8080".to_owned()];
        write_in(&dir, 4242, Path::new("/usr/local/bin/ralphy"), &args).expect("write");
        assert_eq!(read_in(&dir), Some(4242));
        assert_eq!(
            read_exe_in(&dir).as_deref(),
            Some(Path::new("/usr/local/bin/ralphy"))
        );
        assert_eq!(
            read_args_in(&dir),
            args,
            "a restart must bring back the same daemon, not the default one"
        );
        remove_scratch(&dir);
    }

    #[test]
    fn an_argument_with_whitespace_or_an_empty_one_round_trips() {
        // `key=value` per line: the value is taken verbatim, so an argument
        // that is blank or padded survives — the newline-delimited-and-trimmed
        // format this replaced silently dropped both.
        let dir = scratch("verbatim");
        let args = vec![
            "daemon".to_owned(),
            "--allowed-host".to_owned(),
            "  spaced  ".to_owned(),
            String::new(),
        ];
        write_in(&dir, 7, Path::new("/bin/ralphy"), &args).expect("write");
        assert_eq!(read_args_in(&dir), args);
        remove_scratch(&dir);
    }

    #[test]
    fn a_file_from_an_older_build_yields_its_pid_but_no_identity() {
        // The upgrade path: a daemon started by the previous build wrote a bare
        // pid and bare arguments. Its pid is still readable, but nothing in it
        // proves which program is running — so a caller must not kill on it.
        let dir = scratch("legacy");
        std::fs::create_dir_all(&dir).expect("dir");
        std::fs::write(pid_path_in(&dir), "45236\ndaemon\n--port\n7999\n").expect("write");
        assert_eq!(read_in(&dir), Some(45236));
        assert_eq!(read_exe_in(&dir), None, "identity unknown, not matched");
        assert_eq!(
            read_args_in(&dir),
            vec!["daemon".to_owned(), "--port".to_owned(), "7999".to_owned()]
        );
        remove_scratch(&dir);
    }

    #[test]
    fn an_absent_or_unreadable_file_names_nobody() {
        let dir = scratch("absent");
        assert_eq!(read_in(&dir), None);
        std::fs::create_dir_all(&dir).expect("dir");
        std::fs::write(pid_path_in(&dir), "not a pid\narg=--port\n").expect("write");
        assert_eq!(read_in(&dir), None, "a corrupt file names nobody");
        assert_eq!(read_exe_in(&dir), None);
        assert!(
            read_args_in(&dir).is_empty(),
            "and its remaining lines are not an invocation to replay"
        );
        remove_scratch(&dir);
    }

    #[test]
    fn a_second_owner_of_a_store_is_refused() {
        let dir = tempfile::tempdir().expect("temp dir");
        let first = own_store(dir.path()).expect("the first daemon owns the store");
        let second = own_store(dir.path()).expect_err("a second daemon is refused");
        let message = format!("{second:#}");
        assert!(
            message.contains(&dir.path().display().to_string()),
            "the error names the store: {message}"
        );
        drop(first);
        own_store(dir.path()).expect("the store is free once its owner is gone");
    }

    #[test]
    fn clearing_is_idempotent() {
        let dir = scratch("clear");
        write_in(&dir, 7, Path::new("/bin/ralphy"), &[]).expect("write");
        clear_in(&dir);
        clear_in(&dir);
        assert_eq!(read_in(&dir), None);
        remove_scratch(&dir);
    }
}
