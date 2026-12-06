use std::ffi::OsString;

use super::*;

fn pairs(entries: &[(&str, &str)]) -> Vec<(OsString, OsString)> {
    entries
        .iter()
        .map(|(k, v)| (OsString::from(k), OsString::from(v)))
        .collect()
}

fn last_set<'a>(env: &'a ChildEnv, key: &str) -> Option<&'a OsString> {
    env.sets
        .iter()
        .rev()
        .find(|(k, _)| k == key)
        .map(|(_, v)| v)
}

fn is_set(env: &ChildEnv, key: &str) -> bool {
    env.sets.iter().any(|(k, _)| k == key)
}

#[test]
#[expect(
    clippy::disallowed_methods,
    reason = "nextest runs each test in its own process, so a test may change its environment"
)]
fn boot_secrets_are_taken_and_removed() {
    // Fake values only.
    for key in SECRET_ENV {
        std::env::set_var(key, format!("fake-{key}"));
    }

    let token = take_boot_secrets();

    assert_eq!(token, Some(format!("fake-{}", crate::auth::TOKEN_ENV)));
    for key in SECRET_ENV {
        assert!(std::env::var(key).is_err(), "{key} is still set");
    }
}

#[test]
fn the_shell_env_wins_over_the_daemon_env_and_loses_to_the_removals() {
    // Fake values only.
    let shell = pairs(&[
        (crate::auth::TOKEN_ENV, "fake-token"),
        (EVENTS_TOKEN_ENV, "fake-events"),
        ("CLAUDE_CODE_SESSION_ID", "fake-session"),
        ("NO_COLOR", "1"),
        ("OPERATOR_VAR", "from-shell"),
        ("CODEX_HOME", "/shell/codex"),
    ]);
    let extra = pairs(&[("CODEX_HOME", "/vendor/codex")]);

    let env = compose(ChildKind::Terminal, &shell, &extra);

    for key in [
        crate::auth::TOKEN_ENV,
        EVENTS_TOKEN_ENV,
        "CLAUDE_CODE_SESSION_ID",
        "NO_COLOR",
    ] {
        assert!(!is_set(&env, key), "{key} from the shell is set");
        assert!(
            env.removals.iter().any(|r| r == key),
            "{key} is not removed"
        );
    }
    assert_eq!(
        last_set(&env, "OPERATOR_VAR"),
        Some(&OsString::from("from-shell"))
    );
    assert_eq!(
        last_set(&env, "CODEX_HOME"),
        Some(&OsString::from("/vendor/codex"))
    );
    assert_eq!(
        last_set(&env, "TERM"),
        Some(&OsString::from("xterm-256color"))
    );
}

#[test]
fn the_shell_only_names_are_never_copied() {
    let shell = pairs(&[
        ("PWD", "/somewhere"),
        ("OLDPWD", "/before"),
        ("SHLVL", "3"),
        ("_", "/usr/bin/env"),
        ("RALPHY_RESOLVING_SHELL_ENV", "1"),
        ("KEPT", "yes"),
    ]);

    for kind in [ChildKind::Terminal, ChildKind::Pipe] {
        let env = compose(kind, &shell, &[]);
        for key in ["PWD", "OLDPWD", "SHLVL", "_", "RALPHY_RESOLVING_SHELL_ENV"] {
            assert!(!is_set(&env, key), "{key} is set for {kind:?}");
        }
        assert!(is_set(&env, "KEPT"));
    }
}

#[test]
fn a_pipe_child_removes_only_the_secrets() {
    let shell = pairs(&[("NO_COLOR", "1"), ("CLAUDECODE", "1")]);

    let env = compose(ChildKind::Pipe, &shell, &[]);

    let expected: Vec<OsString> = SECRET_ENV.iter().map(OsString::from).collect();
    assert_eq!(env.removals, expected);
    assert!(is_set(&env, "NO_COLOR"));
    assert!(is_set(&env, "CLAUDECODE"));
    assert!(!is_set(&env, "TERM"));
}
