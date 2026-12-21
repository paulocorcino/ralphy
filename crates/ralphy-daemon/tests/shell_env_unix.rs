//! The login shell resolve against a real shell and a profile in a temporary `HOME`.
#![cfg(unix)]
#![expect(
    clippy::tests_outside_test_module,
    reason = "an integration test crate is the test module"
)]
#![expect(
    clippy::disallowed_methods,
    reason = "nextest runs each test in its own process, so a test may change its environment"
)]

use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

use ralphy_daemon::dispatch::{ProcessSpawner, Spawner};
use ralphy_daemon::session::{Session, SessionSpec};
use ralphy_daemon::shell_env::{parse_env, resolve_login_shell, LoginShell, ResolveError};

/// The guard Ubuntu's default `.bashrc` starts with: a shell that is not
/// interactive reads no further.
const INTERACTIVE_GUARD: &str = "case $- in\n    *i*) ;;\n      *) return;;\nesac\n";

/// Ubuntu's default `.profile` reads `.bashrc` for a login bash.
const PROFILE: &str = "if [ -f \"$HOME/.bashrc\" ]; then . \"$HOME/.bashrc\"; fi\n";

fn bash() -> Option<PathBuf> {
    ["/bin/bash", "/usr/bin/bash"]
        .into_iter()
        .map(PathBuf::from)
        .find(|p| p.is_file())
}

fn home_with_bashrc(bashrc: &str) -> tempfile::TempDir {
    let home = tempfile::tempdir().expect("temporary home");
    std::fs::write(home.path().join(".profile"), PROFILE).expect("write .profile");
    let text = format!("{INTERACTIVE_GUARD}{bashrc}");
    std::fs::write(home.path().join(".bashrc"), text).expect("write .bashrc");
    home
}

fn request(shell: &Path, home: &Path, timeout: Duration) -> LoginShell {
    LoginShell {
        shell: shell.to_path_buf(),
        program: PathBuf::from(env!("CARGO_BIN_EXE_shell_env_test_child")),
        home: Some(home.to_path_buf()),
        timeout,
    }
}

fn value<'a>(vars: &'a [(String, String)], name: &str) -> Option<&'a str> {
    vars.iter()
        .find(|(n, _)| n == name)
        .map(|(_, v)| v.as_str())
}

#[test]
fn a_profile_export_reaches_the_resolved_env() {
    let Some(bash) = bash() else { return };
    let home = home_with_bashrc("export RALPHY_TEST_FROM_BASHRC=after-the-guard\n");
    let got = resolve_login_shell(&request(&bash, home.path(), Duration::from_secs(20)))
        .expect("the shell resolves");
    assert_eq!(
        value(&got.vars, "RALPHY_TEST_FROM_BASHRC"),
        Some("after-the-guard")
    );
}

#[test]
fn a_banner_in_the_real_shell_is_ignored() {
    let Some(bash) = bash() else { return };
    let home = home_with_bashrc("echo 'Welcome to the box'\nexport RALPHY_TEST_B=1\n");
    let got = resolve_login_shell(&request(&bash, home.path(), Duration::from_secs(20)))
        .expect("the banner does not break the resolve");
    assert_eq!(value(&got.vars, "RALPHY_TEST_B"), Some("1"));
}

/// macOS has no `/proc`: signal 0 to the group tells whether any process is left.
#[cfg(not(target_os = "linux"))]
#[expect(unsafe_code, reason = "FFI: libc::kill with signal 0 sends nothing")]
fn group_has_a_process(pgid: i32) -> bool {
    // SAFETY: signal 0 only checks that the group exists and may be signalled.
    unsafe { libc::kill(-pgid, 0) == 0 }
}

#[cfg(target_os = "linux")]
fn group_has_a_process(pgid: i32) -> bool {
    std::fs::read_dir("/proc")
        .expect("read /proc")
        .filter_map(Result::ok)
        .filter_map(|e| std::fs::read_to_string(e.path().join("stat")).ok())
        .any(|stat| {
            // Fields after the `(comm)`: state, ppid, pgrp.
            let rest = stat.rsplit_once(')').map_or("", |(_, r)| r);
            let mut fields = rest.split_whitespace();
            let state = fields.next();
            let pgrp = fields.nth(1).and_then(|f| f.parse::<i32>().ok());
            state != Some("Z") && pgrp == Some(pgid)
        })
}

#[test]
fn a_hanging_profile_costs_one_timeout() {
    let Some(bash) = bash() else { return };
    let home = home_with_bashrc("echo $$ > \"$HOME/shell.pid\"\nsleep 999\n");
    let timeout = Duration::from_secs(3);
    let started = Instant::now();
    let got = resolve_login_shell(&request(&bash, home.path(), timeout));
    assert!(
        started.elapsed() < timeout + Duration::from_secs(2),
        "took {:?}",
        started.elapsed()
    );
    assert!(matches!(got, Err(ResolveError::Timeout)), "{got:?}");
    let pid: i32 = std::fs::read_to_string(home.path().join("shell.pid"))
        .expect("the profile wrote its pid")
        .trim()
        .parse()
        .expect("a pid");
    let deadline = Instant::now() + Duration::from_secs(2);
    while group_has_a_process(pid) && Instant::now() < deadline {
        std::thread::sleep(Duration::from_millis(50));
    }
    assert!(!group_has_a_process(pid), "a process of the group is left");
}

#[test]
fn a_shell_that_closes_its_output_and_stays_costs_one_timeout() {
    let Some(bash) = bash() else { return };
    let home = home_with_bashrc(
        "exec >&-
sleep 999
",
    );
    let timeout = Duration::from_secs(3);
    let started = Instant::now();
    let got = resolve_login_shell(&request(&bash, home.path(), timeout));
    assert!(
        started.elapsed() < timeout + Duration::from_secs(2),
        "took {:?}",
        started.elapsed()
    );
    assert!(matches!(got, Err(ResolveError::Timeout)), "{got:?}");
}

#[test]
fn a_profile_job_that_holds_the_output_does_not_cost_a_timeout() {
    let Some(bash) = bash() else { return };
    let home = home_with_bashrc("export RALPHY_TEST_J=1\nsleep 999 &\n");
    let timeout = Duration::from_secs(20);
    let started = Instant::now();
    let got = resolve_login_shell(&request(&bash, home.path(), timeout))
        .expect("the printed environment is used");
    assert!(
        started.elapsed() < Duration::from_secs(10),
        "took {:?}",
        started.elapsed()
    );
    assert_eq!(value(&got.vars, "RALPHY_TEST_J"), Some("1"));
}

#[cfg(target_os = "linux")]
fn thread_count() -> usize {
    std::fs::read_dir("/proc/self/task")
        .expect("read /proc/self/task")
        .count()
}

#[cfg(target_os = "linux")]
#[test]
fn a_timeout_with_a_detached_pipe_holder_leaves_no_thread() {
    let Some(bash) = bash() else { return };
    let home = home_with_bashrc(
        "setsid sh -c 'echo $$ > \"$HOME/detached.pid\"; exec sleep 999' &\nsleep 999\n",
    );
    let before = thread_count();
    let got = resolve_login_shell(&request(&bash, home.path(), Duration::from_secs(3)));
    let after = thread_count();
    if let Ok(pid) = std::fs::read_to_string(home.path().join("detached.pid")) {
        ralphy_proc_util::kill_tree_by_pid(pid.trim().parse().expect("a pid"));
    }
    assert!(matches!(got, Err(ResolveError::Timeout)), "{got:?}");
    assert_eq!(after, before, "a reader thread is left");
}

#[test]
fn a_missing_shell_is_reported() {
    let home = tempfile::tempdir().expect("temporary home");
    let shell = home.path().join("no-such-shell");
    let got = resolve_login_shell(&request(&shell, home.path(), Duration::from_secs(5)));
    assert!(matches!(got, Err(ResolveError::NoShell)), "{got:?}");
}

fn installed(name: &str) -> Option<PathBuf> {
    ["/bin", "/usr/bin", "/usr/local/bin"]
        .into_iter()
        .map(|dir| Path::new(dir).join(name))
        .find(|p| p.is_file())
}

#[test]
fn a_zsh_profile_export_reaches_the_resolved_env() {
    let Some(zsh) = installed("zsh") else { return };
    let home = tempfile::tempdir().expect("temporary home");
    std::fs::write(home.path().join(".zshrc"), "export RALPHY_TEST_Z=zsh\n").expect("write");
    let got = resolve_login_shell(&request(&zsh, home.path(), Duration::from_secs(20)))
        .expect("zsh resolves");
    assert_eq!(value(&got.vars, "RALPHY_TEST_Z"), Some("zsh"));
}

#[test]
fn a_fish_config_export_reaches_the_resolved_env() {
    let Some(fish) = installed("fish") else {
        return;
    };
    let home = tempfile::tempdir().expect("temporary home");
    let dir = home.path().join(".config").join("fish");
    std::fs::create_dir_all(&dir).expect("config dir");
    std::fs::write(dir.join("config.fish"), "set -gx RALPHY_TEST_F fish\n").expect("write");
    let got = resolve_login_shell(&request(&fish, home.path(), Duration::from_secs(20)))
        .expect("fish resolves");
    assert_eq!(value(&got.vars, "RALPHY_TEST_F"), Some("fish"));
}

/// Point the daemon's shell environment at `home` and bash, then start it.
fn start_daemon_shell_env(bash: &Path, home: &Path) {
    std::env::set_var("HOME", home);
    std::env::set_var("SHELL", bash);
    std::env::set_var(
        "RALPHY_EXE_OVERRIDE",
        env!("CARGO_BIN_EXE_shell_env_test_child"),
    );
    ralphy_daemon::shell_env::start_background();
}

/// Rewrite `.bashrc`; the size changes with each call, so the cache sees an edit
/// even within one tick of the clock.
fn edit_bashrc(home: &Path, bashrc: &str) {
    let text = format!("{INTERACTIVE_GUARD}{bashrc}");
    std::fs::write(home.join(".bashrc"), text).expect("write .bashrc");
}

#[tokio::test]
async fn a_profile_edit_reaches_the_next_spawn() {
    let Some(bash) = bash() else { return };
    let home = home_with_bashrc(
        "export RALPHY_TEST_X=1
",
    );
    start_daemon_shell_env(&bash, home.path());
    let first = pty_env(home.path()).await;
    assert_eq!(value(&first, "RALPHY_TEST_X"), Some("1"));
    edit_bashrc(
        home.path(),
        "export RALPHY_TEST_X=2 # edited
",
    );
    let second = pty_env(home.path()).await;
    assert_eq!(value(&second, "RALPHY_TEST_X"), Some("2"));
}

#[tokio::test]
async fn a_profile_export_of_a_secret_never_reaches_a_child() {
    let Some(bash) = bash() else { return };
    let home = home_with_bashrc(
        "export RALPHY_TELEGRAM_TOKEN=leaked-token
export CLAUDECODE=1
         export RALPHY_TEST_S=kept
",
    );
    start_daemon_shell_env(&bash, home.path());
    let pty = pty_env(home.path()).await;
    assert_eq!(value(&pty, "RALPHY_TEST_S"), Some("kept"));
    assert_eq!(value(&pty, "RALPHY_TELEGRAM_TOKEN"), None);
    assert_eq!(value(&pty, "CLAUDECODE"), None);
    let pipe = pipe_env(home.path());
    assert_eq!(value(&pipe, "RALPHY_TEST_S"), Some("kept"));
    assert_eq!(value(&pipe, "RALPHY_TELEGRAM_TOKEN"), None);
}

#[tokio::test]
async fn the_session_env_does_not_depend_on_the_daemon_start_env() {
    let Some(bash) = bash() else { return };
    let home = home_with_bashrc(
        "export RALPHY_TEST_P=profile
",
    );
    start_daemon_shell_env(&bash, home.path());
    let starts: [Option<&str>; 3] = [Some("profile"), Some("other"), None];
    for (n, start) in starts.into_iter().enumerate() {
        match start {
            Some(v) => std::env::set_var("RALPHY_TEST_P", v),
            None => std::env::remove_var("RALPHY_TEST_P"),
        }
        edit_bashrc(
            home.path(),
            &format!(
                "export RALPHY_TEST_P=profile{}
",
                " ".repeat(n)
            ),
        );
        let got = pty_env(home.path()).await;
        assert_eq!(
            value(&got, "RALPHY_TEST_P"),
            Some("profile"),
            "start {start:?}"
        );
    }
}

#[tokio::test]
async fn a_failed_resolve_keeps_the_last_good_env() {
    let Some(bash) = bash() else { return };
    let home = home_with_bashrc(
        "export RALPHY_TEST_G=good
",
    );
    start_daemon_shell_env(&bash, home.path());
    edit_bashrc(
        home.path(),
        "export RALPHY_TEST_G=hung
sleep 999
",
    );
    let got = pty_env(home.path()).await;
    assert_eq!(value(&got, "RALPHY_TEST_G"), Some("good"));
}

#[test]
fn one_warning_per_failure_reason() {
    let Some(bash) = bash() else { return };
    let log = capture_log();
    let home = home_with_bashrc(
        "export RALPHY_TEST_W=profile-value-1
exit 3
",
    );
    start_daemon_shell_env(&bash, home.path());
    edit_bashrc(
        home.path(),
        "export RALPHY_TEST_W=profile-value-22
exit 3
",
    );
    drop(ralphy_daemon::shell_env::current());
    let text = log.text();
    assert_eq!(text.matches("WARN").count(), 1, "{text}");
    assert!(!text.contains("profile-value"), "{text}");
}

const ENV_END: &str = "RALPHY_SHELL_ENV_END";

/// The environment a console child gets: the helper prints it in its PTY.
async fn pty_env(cwd: &Path) -> Vec<(String, String)> {
    let mut session = Session::spawn(SessionSpec {
        program: env!("CARGO_BIN_EXE_shell_env_test_child").into(),
        args: Vec::new(),
        cwd: cwd.to_path_buf(),
        rows: 24,
        cols: 80,
        env: Vec::new(),
        name: None,
        status: None,
        unreported_reason: None,
        start_notice: None,
        conversation: None,
    })
    .expect("spawn the console child");
    let mut rx = session.take_output();
    let mut text = String::new();
    let read = tokio::time::timeout(Duration::from_secs(20), async {
        while let Some(chunk) = rx.recv().await {
            text.push_str(&String::from_utf8_lossy(&chunk));
            if text.contains(ENV_END) {
                break;
            }
        }
    })
    .await;
    assert!(
        read.is_ok(),
        "the console child printed no environment: {text}"
    );
    parse_env(&text).expect("the console child's environment")
}

/// The environment a `ralphy` child of a run gets, on pipes.
fn pipe_env(cwd: &Path) -> Vec<(String, String)> {
    let program = std::ffi::OsString::from(env!("CARGO_BIN_EXE_shell_env_test_child"));
    let mut child = ProcessSpawner
        .spawn(&program, &[], cwd, None)
        .expect("spawn the pipe child");
    let mut text = String::new();
    std::io::Read::read_to_string(&mut child.take_output().expect("the output"), &mut text)
        .expect("read the pipe child");
    drop(child.wait());
    parse_env(&text).expect("the pipe child's environment")
}

/// Every log line written while the returned value lives.
struct Captured {
    written: Written,
    _guard: tracing::subscriber::DefaultGuard,
}

impl Captured {
    fn text(&self) -> String {
        String::from_utf8_lossy(&self.written.0.lock().expect("a test lock")).into_owned()
    }
}

#[derive(Clone, Default)]
struct Written(Arc<Mutex<Vec<u8>>>);

impl std::io::Write for Written {
    fn write(&mut self, buf: &[u8]) -> std::io::Result<usize> {
        self.0.lock().expect("a test lock").extend_from_slice(buf);
        Ok(buf.len())
    }
    fn flush(&mut self) -> std::io::Result<()> {
        Ok(())
    }
}

impl<'a> tracing_subscriber::fmt::MakeWriter<'a> for Written {
    type Writer = Self;
    fn make_writer(&'a self) -> Self {
        self.clone()
    }
}

fn capture_log() -> Captured {
    let written = Written::default();
    let subscriber = tracing_subscriber::fmt()
        .with_writer(written.clone())
        .with_ansi(false)
        .finish();
    let guard = tracing::subscriber::set_default(subscriber);
    tracing::callsite::rebuild_interest_cache();
    Captured {
        written,
        _guard: guard,
    }
}
