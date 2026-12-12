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
        let got = login_plan(&facts(LoginSystem::Macos, true, no_tray, &[]));
        assert_eq!(got, want, "no_tray {no_tray}");
    }
}

#[test]
fn with_no_desktop_session_install_stays_as_it_is() {
    let cases = [
        (LoginSystem::Windows, DaemonStartup, vec![TrayStartup]),
        (LoginSystem::Linux, DaemonUnit, vec![]),
        (LoginSystem::Macos, DaemonAgent, vec![]),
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
fn windows_never_starts_both_at_login() {
    let sets: [&[LoginEntry]; 4] = [
        &[],
        &[DaemonStartup],
        &[TrayStartup],
        &[DaemonStartup, TrayStartup],
    ];
    for existing in sets {
        for no_tray in [false, true] {
            let got = login_plan(&facts(LoginSystem::Windows, true, no_tray, existing));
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
                "existing {existing:?} no_tray {no_tray}: {after:?}"
            );
        }
    }
}
