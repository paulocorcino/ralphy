//! `ralphy telegram disable` on a scratch store, which has no bot of a person.

use std::path::Path;

use ralphy_daemon::sealed::Secret;

/// What `ralphy telegram disable` prints on `store`; it must succeed.
fn disable(store: &Path) -> String {
    let out = crate::support::ralphy_command()
        .args(["telegram", "disable"])
        .env("RALPHY_DAEMON_DIR", store)
        .output()
        .expect("spawning ralphy");
    assert!(out.status.success(), "{out:?}");
    String::from_utf8_lossy(&out.stdout).trim().to_owned()
}

#[test]
fn disable_removes_a_token_that_does_not_open_or_has_no_settings() {
    let root = tempfile::tempdir().expect("a scratch store");
    let settings = root.path().join("telegram.toml");
    let token = Secret::TelegramToken.path_in(root.path());

    std::fs::write(&settings, "chat_id = 7\n").expect("the settings");
    std::fs::write(&token, "RALPHY-SEALED 1\n").expect("a damaged token");
    assert_eq!(disable(root.path()), "Telegram config removed.");
    assert!(!settings.exists() && !token.exists());

    // A setup that stopped between its two writes.
    std::fs::write(&token, "123:abc").expect("a token alone");
    let said = disable(root.path());
    assert_eq!(
        said,
        "Telegram was not configured. Any file left from a setup is removed."
    );
    assert!(!token.exists());
}
