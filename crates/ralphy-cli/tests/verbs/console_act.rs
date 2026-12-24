//! `ralphy console deactivate`, `continue`, `new` and `auto-sleep on|off` run
//! only from the operator's own terminal: an agent never stops or starts a
//! console, and never changes when one goes to sleep.

/// The name is one no console has: a scratch store still finds the default
/// port, where the developer's own daemon may answer.
#[test]
fn the_verbs_that_act_refuse_inside_a_console() {
    let store = tempfile::tempdir().expect("a scratch store");
    let name = "no-such-console-of-a-test";
    let rows = [
        ["deactivate", name],
        ["continue", name],
        ["new", name],
        ["auto-sleep", "on"],
        ["auto-sleep", "off"],
    ];
    for verb in rows {
        let out = crate::support::ralphy_command()
            .arg("console")
            .args(verb)
            .env("RALPHY_DAEMON_DIR", store.path())
            .env("RALPHY_CONSOLE_ID", "12")
            .output()
            .expect("running ralphy console");
        let text = String::from_utf8_lossy(&out.stderr).into_owned();
        assert_eq!(out.status.code(), Some(2), "{verb:?}: {text}");
        assert!(
            text.contains("not from inside a console"),
            "{verb:?}: {text}"
        );
    }
}
