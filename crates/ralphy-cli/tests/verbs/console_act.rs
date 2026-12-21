//! `ralphy console deactivate`, `continue` and `new` run only from the
//! operator's own terminal: an agent never stops or starts a console.

/// The name is one no console has: a scratch store still finds the default
/// port, where the developer's own daemon may answer.
#[test]
fn the_verbs_that_act_refuse_inside_a_console() {
    let store = tempfile::tempdir().expect("a scratch store");
    for verb in ["deactivate", "continue", "new"] {
        let out = crate::support::ralphy_command()
            .args(["console", verb, "no-such-console-of-a-test"])
            .env("RALPHY_DAEMON_DIR", store.path())
            .env("RALPHY_CONSOLE_ID", "12")
            .output()
            .expect("running ralphy console");
        let text = String::from_utf8_lossy(&out.stderr).into_owned();
        assert_eq!(out.status.code(), Some(2), "{verb}: {text}");
        assert!(text.contains("not from inside a console"), "{verb}: {text}");
    }
}
