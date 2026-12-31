use super::*;

// --- resolve_opencode_model precedence ---
/// The flag wins over the persisted model; an absent or empty flag falls
/// through to it; nothing anywhere is `None`.
#[test]
fn resolve_opencode_model_precedence() {
    // (case, flag, persisted, expected)
    type Row<'a> = (&'a str, Option<&'a str>, Option<&'a str>, Option<&'a str>);
    let rows: [Row<'_>; 4] = [
        ("flag wins", Some("flag"), Some("persisted"), Some("flag")),
        (
            "persisted when the flag is absent",
            None,
            Some("kimi-for-coding/k2p7"),
            Some("kimi-for-coding/k2p7"),
        ),
        ("both unset", None, None, None),
        (
            "an empty flag falls through",
            Some(""),
            Some("k2p7"),
            Some("k2p7"),
        ),
    ];
    for (case, flag, persisted, want) in rows {
        assert_eq!(
            resolve_opencode_model(flag.map(str::to_owned), persisted.map(str::to_owned)),
            want.map(str::to_owned),
            "{case}"
        );
    }
}

// --- resolve_str / resolve_u64 precedence ---
/// The flag wins, then the persisted value, then the default; an empty flag
/// or an empty persisted value counts as absent, and with neither set the
/// default comes back byte for byte.
#[test]
fn resolve_str_precedence() {
    // (case, flag, persisted, default, expected)
    type Row<'a> = (&'a str, Option<&'a str>, Option<&'a str>, &'a str, &'a str);
    let rows: [Row<'_>; 5] = [
        (
            "flag wins",
            Some("flag"),
            Some("persisted"),
            "default",
            "flag",
        ),
        (
            "persisted when the flag is absent",
            None,
            Some("persisted"),
            "default",
            "persisted",
        ),
        (
            "an empty flag falls through",
            Some(""),
            Some("persisted"),
            "default",
            "persisted",
        ),
        (
            "an empty persisted value falls through",
            None,
            Some(""),
            "default",
            "default",
        ),
        (
            "the default verbatim",
            None,
            None,
            "origin/main",
            "origin/main",
        ),
    ];
    for (case, flag, persisted, default, want) in rows {
        assert_eq!(
            resolve_str(
                flag.map(str::to_owned),
                persisted.map(str::to_owned),
                default
            ),
            want,
            "{case}"
        );
    }
}

/// Flag, then the agent's own key, then `claude.*_effort`, then nothing. An own
/// value that is only Copilot's passes, and an empty one is unset.
#[test]
fn resolve_effort_prefers_the_flag_then_the_own_key_then_the_shared_one() {
    // (case, flag, own, shared, expected)
    type Row<'a> = (
        &'a str,
        Option<Effort>,
        Option<&'a str>,
        Option<Effort>,
        Option<&'a str>,
    );
    let (high, low) = (Some(Effort::High), Some(Effort::Low));
    let rows: [Row<'_>; 6] = [
        ("the flag wins", high, Some("medium"), low, Some("high")),
        ("own over shared", None, Some("high"), low, Some("high")),
        (
            "a Copilot level",
            None,
            Some("minimal"),
            low,
            Some("minimal"),
        ),
        ("an empty own value", None, Some(""), low, Some("low")),
        ("shared only", None, None, low, Some("low")),
        ("nothing set", None, None, None, None),
    ];
    for (case, flag, own, shared, want) in rows {
        assert_eq!(resolve_effort(flag, own, shared).as_deref(), want, "{case}");
    }
}

#[test]
fn a_wrong_shared_effort_is_an_error_that_names_its_key() {
    let read = |value| parse_shared_effort("claude.exec_effort", value);
    assert_eq!(read(Some("low")).unwrap(), Some(Effort::Low));
    assert_eq!(read(Some("")).unwrap(), None);
    let error = read(Some("extreme")).unwrap_err().to_string();
    assert!(error.contains("claude.exec_effort"), "{error}");
    assert!(error.contains("extreme"), "{error}");
}

#[test]
fn resolve_u64_flag_wins_then_persisted_then_default() {
    assert_eq!(resolve_u64(Some(10), Some(20), 90), 10);
    assert_eq!(resolve_u64(None, Some(20), 90), 20);
    assert_eq!(resolve_u64(None, None, 90), 90);
    // An explicit `0` (`--max-minutes-per-issue 0`) is a deliberate "no cap",
    // not an absent value.
    assert_eq!(resolve_u64(Some(0), Some(90), 30), 0);
}

// --- resolve_assignee precedence ---

#[test]
fn resolve_assignee_precedence() {
    // --assignee X wins over config.
    assert_eq!(
        resolve_assignee(Some("X"), false, Some("cfg")),
        Some("X".to_owned())
    );
    // --no-assignee forces None even over a set config.
    assert_eq!(resolve_assignee(None, true, Some("cfg")), None);
    // Neither flag: persisted config is used.
    assert_eq!(
        resolve_assignee(None, false, Some("cfg")),
        Some("cfg".to_owned())
    );
    // Nothing anywhere: no filter.
    assert_eq!(resolve_assignee(None, false, None), None);
    // Empty strings are treated as unset: an empty flag falls through to the
    // persisted value, and an empty persisted value falls through to None.
    assert_eq!(
        resolve_assignee(Some(""), false, Some("cfg")),
        Some("cfg".to_owned())
    );
    assert_eq!(resolve_assignee(None, false, Some("")), None);
}

// --- resolve_remote_control precedence ---

#[test]
fn resolve_remote_control_precedence() {
    // flag on wins over persisted off.
    assert!(resolve_remote_control(true, false, Some(false)));
    // --no wins over persisted on.
    assert!(!resolve_remote_control(false, true, Some(true)));
    // persisted on used when no flag.
    assert!(resolve_remote_control(false, false, Some(true)));
    // default OFF.
    assert!(!resolve_remote_control(false, false, None));
    // remote_control precedes no_remote_control.
    assert!(resolve_remote_control(true, true, None));
}

// --- parse_branch_mode ---

#[test]
fn parse_branch_mode_ok_arms() {
    assert_eq!(parse_branch_mode("new").unwrap(), BranchMode::New);
    assert_eq!(parse_branch_mode("current").unwrap(), BranchMode::Current);
}

#[test]
fn parse_branch_mode_rejects_unknown() {
    let err = parse_branch_mode("sideways").unwrap_err();
    assert!(
        err.to_string().contains("must be 'new' or 'current'"),
        "got: {err}"
    );
}
