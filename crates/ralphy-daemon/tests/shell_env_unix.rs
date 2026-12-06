//! The login shell resolve against a real shell and a profile in a temporary `HOME`.
#![cfg(unix)]
#![expect(
    clippy::tests_outside_test_module,
    reason = "an integration test crate is the test module"
)]

use std::path::{Path, PathBuf};
use std::time::{Duration, Instant};

use ralphy_daemon::shell_env::{resolve_login_shell, LoginShell, ResolveError};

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
