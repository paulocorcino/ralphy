//! What an install does when the sent version, or the host, cannot replace the old one.

use super::*;

/// The latest release can be too old to replace another version. A development build sends it.
#[test]
fn a_version_with_no_checklist_goes_only_where_there_is_no_ralphy() {
    let too_old = || out(2, "", "error: unexpected argument '--checklist' found");
    let mut after = description("linux");
    (after.running, after.autostart) = (false, false);
    for (first, placed) in [(out(127, "", "not found"), true), (clap_refusal(), false)] {
        let store = tempfile::tempdir().unwrap();
        let mut fake = linux_host(LINUX_PROBE, first, &after, BINARY);
        fake.answers.retain(|(needle, _)| needle != "--checklist");
        let mut fake = fake
            .answer("--checklist", too_old())
            .answer("mv -f", out(0, "", ""));
        let here = local(store.path(), "v0.1.0-rc.30", "linux-x64");
        let (result, _) = run(&mut fake, &here, &mut Fixed::default());
        assert_eq!(result.is_ok(), placed, "{result:?}");
        assert_eq!(fake.index_of("mv -f").is_some(), placed);
        assert_eq!(fake.index_of("--take-place"), None);
    }
}

/// Each row: the facts of the host, the end of its change, and the reason that is given.
#[test]
fn an_install_that_cannot_replace_the_old_version_fails() {
    let full = Checklist {
        free_bytes: Some(0),
        ..good()
    };
    let went_back = || out(1, "", "Error: it went back\n");
    for (facts, reason, tried) in [(full, "disk space", false), (good(), "it went back", true)] {
        let store = tempfile::tempdir().unwrap();
        let after = description("linux");
        let mut fake = linux_host(LINUX_PROBE, clap_refusal(), &after, BINARY);
        let replaced = ["--checklist", "--take-place"];
        fake.answers
            .retain(|(needle, _)| !replaced.contains(&needle.as_str()));
        let mut fake = fake
            .answer("--checklist", json(&facts))
            .answer("--take-place", went_back());
        let here = local(store.path(), "v0.1.0-rc.30", "linux-x64");
        let (result, _) = run(&mut fake, &here, &mut Fixed::default());
        let said = format!("{:#}", result.expect_err(reason));
        assert!(said.contains(reason), "{said}");
        assert_eq!(fake.index_of("--take-place").is_some(), tried, "{reason}");
    }
}
