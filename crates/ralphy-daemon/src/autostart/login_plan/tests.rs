use super::{login_plan, LoginEntry, LoginFacts, LoginPlan, LoginSystem};
use LoginEntry::{DaemonAgent, DaemonStartup, DaemonUnit, TrayAgent, TrayAutostart, TrayStartup};

fn facts(system: LoginSystem, desktop: bool, no_tray: bool, existing: &[LoginEntry]) -> LoginFacts {
    LoginFacts {
        system,
        desktop_session: desktop,
        no_tray,
        existing: existing.to_vec(),
    }
}

fn plan(write: &[LoginEntry], remove: &[LoginEntry]) -> LoginPlan {
    LoginPlan {
        write: write.to_vec(),
        remove: remove.to_vec(),
    }
}

#[test]
fn windows_moves_the_daemon_entry_to_the_tray() {
    let cases = [
        (vec![DaemonStartup], plan(&[TrayStartup], &[DaemonStartup])),
        (vec![], plan(&[TrayStartup], &[])),
        (vec![TrayStartup], plan(&[TrayStartup], &[])),
    ];
    for (existing, want) in cases {
        let got = login_plan(&facts(LoginSystem::Windows, true, false, &existing));
        assert_eq!(got, want, "existing {existing:?}");
    }
}

#[test]
fn windows_without_the_tray_keeps_the_daemon_entry() {
    let cases = [
        (vec![TrayStartup], plan(&[DaemonStartup], &[TrayStartup])),
        (vec![], plan(&[DaemonStartup], &[])),
        (vec![DaemonStartup], plan(&[DaemonStartup], &[])),
    ];
    for (existing, want) in cases {
        let got = login_plan(&facts(LoginSystem::Windows, true, true, &existing));
        assert_eq!(got, want, "existing {existing:?}");
    }
}

#[test]
fn linux_adds_the_tray_next_to_the_unit() {
    let cases = [
        (false, plan(&[DaemonUnit, TrayAutostart], &[])),
        (true, plan(&[DaemonUnit], &[])),
    ];
    for (no_tray, want) in cases {
        let got = login_plan(&facts(LoginSystem::Linux, true, no_tray, &[]));
        assert_eq!(got, want, "no_tray {no_tray}");
    }
}

#[test]
fn macos_adds_the_tray_next_to_the_agent() {
    let cases = [
        (false, plan(&[DaemonAgent, TrayAgent], &[])),
        (true, plan(&[DaemonAgent], &[])),
    ];
    for (no_tray, want) in cases {
        // Over SSH too: another computer adds a Mac that way.
        for desktop in [true, false] {
            let got = login_plan(&facts(LoginSystem::Macos, desktop, no_tray, &[]));
            assert_eq!(got, want, "no_tray {no_tray} desktop {desktop}");
        }
    }
}

#[test]
fn with_no_desktop_session_install_stays_as_it_is() {
    let cases = [
        (LoginSystem::Windows, DaemonStartup, vec![]),
        (LoginSystem::Linux, DaemonUnit, vec![]),
    ];
    for (system, daemon_entry, existing) in cases {
        for no_tray in [false, true] {
            let got = login_plan(&facts(system, false, no_tray, &existing));
            assert_eq!(
                got,
                plan(&[daemon_entry], &[]),
                "{system:?} no_tray {no_tray}"
            );
        }
    }
}

#[test]
fn windows_with_no_desktop_session_keeps_a_tray_entry_left_at_login() {
    let got = login_plan(&facts(LoginSystem::Windows, false, false, &[TrayStartup]));
    assert_eq!(got, plan(&[TrayStartup], &[]));
}

#[test]
fn windows_never_starts_both_at_login() {
    let sets: [&[LoginEntry]; 4] = [
        &[],
        &[DaemonStartup],
        &[TrayStartup],
        &[DaemonStartup, TrayStartup],
    ];
    for (existing, desktop, no_tray) in windows_cases(&sets) {
        let got = login_plan(&facts(LoginSystem::Windows, desktop, no_tray, existing));
        let mut after: Vec<LoginEntry> = existing
            .iter()
            .copied()
            .filter(|entry| !got.remove.contains(entry))
            .collect();
        for entry in &got.write {
            if !after.contains(entry) {
                after.push(*entry);
            }
        }
        let startups = after
            .iter()
            .filter(|entry| matches!(entry, DaemonStartup | TrayStartup))
            .count();
        assert_eq!(
            startups, 1,
            "existing {existing:?} desktop {desktop} no_tray {no_tray}: {after:?}"
        );
    }
}

/// Every set of existing entries, with and without a desktop session and `--no-tray`.
fn windows_cases<'a>(sets: &[&'a [LoginEntry]]) -> Vec<(&'a [LoginEntry], bool, bool)> {
    let mut cases = Vec::new();
    for set in sets {
        for desktop in [true, false] {
            for no_tray in [false, true] {
                cases.push((*set, desktop, no_tray));
            }
        }
    }
    cases
}
