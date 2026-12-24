use super::*;
use crate::host::ssh::tests::out;

fn check(os: HostOs, name: Option<&str>, stderr: &str) -> HostCheck {
    local_name_check(os, name, Some(&out(255, "", stderr)))
}

#[test]
fn the_name_passes_only_with_the_known_key() {
    // format of OpenSSH 9 with PreferredAuthentications=none
    let refused = "paulo@192.168.1.20: Permission denied (publickey,password).\r\n";
    let pass = check(HostOs::MacOs, Some("mac-mini"), refused);
    assert_eq!(pass.status, CheckStatus::Pass);
    assert!(pass.text.contains("mac-mini.local"), "{}", pass.text);
    assert!(!pass.is_blocking());

    let other = check(
        HostOs::MacOs,
        Some("mac-mini"),
        "@ WARNING: REMOTE HOST IDENTIFICATION HAS CHANGED! @\r\n",
    );
    assert_eq!(other.status, CheckStatus::Warn);
    assert!(
        other
            .text
            .contains("another computer answers at mac-mini.local")
            && other.text.ends_with("Give this host a name of its own"),
        "{}",
        other.text
    );
}

#[test]
fn a_name_that_does_not_answer_names_the_fix_of_the_host_system() {
    let unresolved = "ssh: Could not resolve hostname pi.local: No such host is known.\r\n";
    let fixes = [
        (HostOs::Linux, "Install avahi-daemon on the host"),
        (HostOs::Windows, "allow mDNS in the firewall"),
        (
            HostOs::MacOs,
            "Reserve the address of the host in the router",
        ),
    ];
    for (os, fix) in fixes {
        let c = check(os, Some("pi"), unresolved);
        assert_eq!(c.status, CheckStatus::Warn, "{os:?}");
        assert!(
            c.text.contains("cannot reach pi.local") && c.text.contains(fix),
            "{os:?}: {}",
            c.text
        );
    }
    let bad = local_name_check(HostOs::Linux, Some("my_box"), None);
    assert!(
        bad.text.contains("the name my_box cannot be used"),
        "{}",
        bad.text
    );
    let none = local_name_check(HostOs::Linux, None, None);
    assert!(
        none.text.starts_with("could not read the name"),
        "{}",
        none.text
    );
}
