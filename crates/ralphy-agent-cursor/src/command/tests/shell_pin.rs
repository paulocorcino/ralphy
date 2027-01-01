use super::*;
use std::ffi::OsStr;

fn bash() -> PathBuf {
    PathBuf::from(r"C:\Program Files\Git\bin\bash.exe")
}

#[test]
fn powershell_wins_over_git_bash_and_over_the_shell_of_a_git_bash_terminal() {
    for shell in [None, Some(OsStr::new("/usr/bin/bash"))] {
        assert_eq!(
            ShellEnv::choose(true, shell, Some(bash())),
            ShellEnv::PowerShell,
            "SHELL = {shell:?}"
        );
    }
}

#[test]
fn without_powershell_git_bash_is_used_unless_the_operator_set_a_shell() {
    assert_eq!(
        ShellEnv::choose(false, None, Some(bash())),
        ShellEnv::GitBash(bash())
    );
    assert_eq!(
        ShellEnv::choose(false, Some(OsStr::new("/usr/bin/fish")), Some(bash())),
        ShellEnv::Inherited
    );
    assert_eq!(ShellEnv::choose(false, None, None), ShellEnv::Inherited);
}

#[test]
fn powershell_removes_every_variable_of_a_git_bash_terminal() {
    let mut cmd = Command::new("x");
    ShellEnv::PowerShell.apply(&mut cmd);
    let removed: Vec<_> = cmd
        .get_envs()
        .filter(|(_, value)| value.is_none())
        .collect();
    for name in ["SHELL", "MSYSTEM", "EXEPATH"] {
        assert!(
            removed.iter().any(|(key, _)| *key == name),
            "{name} is still inherited: {removed:?}"
        );
    }
}

#[test]
fn git_bash_gets_msystem_with_shell() {
    let mut cmd = Command::new("x");
    ShellEnv::GitBash(bash()).apply(&mut cmd);
    assert_eq!(env_of(&cmd, "SHELL").map(PathBuf::from), Some(bash()));
    assert_eq!(env_of(&cmd, "MSYSTEM").as_deref(), Some("MINGW64"));
}

/// Both builders apply the choice for this host.
#[test]
fn each_builder_applies_the_shell_of_this_host() {
    let mut expected = Command::new("x");
    ShellEnv::of_this_host().apply(&mut expected);
    let shell_vars = |cmd: &Command| -> Vec<_> {
        cmd.get_envs()
            .filter(|(key, _)| GIT_BASH_VARS.iter().any(|name| key == name))
            .map(|(key, value)| (key.to_owned(), value.map(OsStr::to_owned)))
            .collect()
    };
    for cmd in [
        build_cursor_command("s1", None, Path::new("."), Path::new("cfg")),
        build_cursor_init_command(None, Path::new("."), Path::new("cfg")),
    ] {
        assert_eq!(shell_vars(&cmd), shell_vars(&expected));
    }
}
