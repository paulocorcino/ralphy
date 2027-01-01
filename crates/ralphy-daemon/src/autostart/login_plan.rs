//! Which login entries `daemon install` writes and removes (ADR-0097 D10, D12, D14).

/// One entry that starts Ralphy when the user logs in.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum LoginEntry {
    /// The Windows Startup-folder shortcut that starts the daemon.
    DaemonStartup,
    /// The Windows Startup-folder shortcut that starts the tray.
    TrayStartup,
    /// The systemd user unit of the daemon.
    DaemonUnit,
    /// The launchd agent of the daemon.
    DaemonAgent,
    /// The XDG autostart entry of the tray.
    TrayAutostart,
    /// The launchd agent of the tray.
    TrayAgent,
}

/// The system whose login entries the plan names.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum LoginSystem {
    Windows,
    Linux,
    Macos,
}

impl LoginSystem {
    /// Whether an install adds the tray. A Mac has a desktop, also for a command
    /// that runs over SSH; elsewhere that command can be on a server (ADR-0097 D25).
    pub fn takes_a_tray(self, desktop_session: bool) -> bool {
        match self {
            LoginSystem::Macos => true,
            LoginSystem::Windows | LoginSystem::Linux => desktop_session,
        }
    }
}

/// What `daemon install` knows when it plans the login entries.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct LoginFacts {
    pub system: LoginSystem,
    pub desktop_session: bool,
    pub no_tray: bool,
    pub existing: Vec<LoginEntry>,
}

/// The login entries to write and the ones to remove.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct LoginPlan {
    pub write: Vec<LoginEntry>,
    pub remove: Vec<LoginEntry>,
}

/// Plans the login entries; on Windows the tray starts the daemon, so only one of
/// the two Startup entries may stay (ADR-0097 D14).
pub fn login_plan(facts: &LoginFacts) -> LoginPlan {
    let daemon = daemon_entry(facts.system);
    match facts.system {
        LoginSystem::Windows => windows_plan(facts),
        system if !system.takes_a_tray(facts.desktop_session) => LoginPlan {
            write: vec![daemon],
            remove: Vec::new(),
        },
        LoginSystem::Linux => beside_daemon(daemon, LoginEntry::TrayAutostart, facts.no_tray),
        LoginSystem::Macos => beside_daemon(daemon, LoginEntry::TrayAgent, facts.no_tray),
    }
}

fn daemon_entry(system: LoginSystem) -> LoginEntry {
    match system {
        LoginSystem::Windows => LoginEntry::DaemonStartup,
        LoginSystem::Linux => LoginEntry::DaemonUnit,
        LoginSystem::Macos => LoginEntry::DaemonAgent,
    }
}

/// The tray's entry when there is a desktop session, or when an earlier
/// install left it; otherwise the daemon's.
fn windows_plan(facts: &LoginFacts) -> LoginPlan {
    let tray_left = facts.existing.contains(&LoginEntry::TrayStartup);
    let (keep, drop) = if facts.no_tray || !(facts.desktop_session || tray_left) {
        (LoginEntry::DaemonStartup, LoginEntry::TrayStartup)
    } else {
        (LoginEntry::TrayStartup, LoginEntry::DaemonStartup)
    };
    let remove = if facts.existing.contains(&drop) {
        vec![drop]
    } else {
        Vec::new()
    };
    LoginPlan {
        write: vec![keep],
        remove,
    }
}

fn beside_daemon(daemon: LoginEntry, tray: LoginEntry, no_tray: bool) -> LoginPlan {
    let write = if no_tray {
        vec![daemon]
    } else {
        vec![daemon, tray]
    };
    LoginPlan {
        write,
        remove: Vec::new(),
    }
}

#[cfg(test)]
mod tests;
