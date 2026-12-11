use super::*;

const WINDOWS: SessionFacts = SessionFacts {
    system: System::Windows,
    ssh: false,
    wsl: false,
    display: false,
};

const LINUX_DESKTOP: SessionFacts = SessionFacts {
    system: System::Linux,
    ssh: false,
    wsl: false,
    display: true,
};

#[test]
fn a_desktop_session_is_refused_over_ssh_in_wsl_and_without_a_display() {
    assert_eq!(desktop_session(&WINDOWS), Ok(()));
    assert_eq!(desktop_session(&LINUX_DESKTOP), Ok(()));
    let over_ssh = SessionFacts {
        ssh: true,
        ..WINDOWS
    };
    assert_eq!(desktop_session(&over_ssh), Err(NoDesktop::Ssh));
    let in_wsl = SessionFacts {
        wsl: true,
        ..LINUX_DESKTOP
    };
    assert_eq!(desktop_session(&in_wsl), Err(NoDesktop::Wsl));
    let no_display = SessionFacts {
        display: false,
        ..LINUX_DESKTOP
    };
    assert_eq!(desktop_session(&no_display), Err(NoDesktop::NoDisplay));
}

#[test]
fn the_refusal_names_ralphy_daemon() {
    for why in [NoDesktop::Ssh, NoDesktop::Wsl, NoDesktop::NoDisplay] {
        let text = why.to_string();
        assert!(text.contains("ralphy daemon"), "{text}");
        assert!(!text.contains("ADR") && !text.contains("adr/"), "{text}");
    }
}
