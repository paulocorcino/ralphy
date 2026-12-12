//! Which login entries `daemon install` writes and removes (ADR-0097 D10, D12, D14).

/// One entry that starts Ralphy when the user logs in.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum LoginEntry {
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
pub(crate) enum LoginSystem {
    Windows,
    Linux,
    Macos,
}

/// What `daemon install` knows when it plans the login entries.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct LoginFacts {
    pub(crate) system: LoginSystem,
    pub(crate) desktop_session: bool,
    pub(crate) no_tray: bool,
    pub(crate) existing: Vec<LoginEntry>,
}

/// The login entries to write and the ones to remove.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub(crate) struct LoginPlan {
    pub(crate) write: Vec<LoginEntry>,
    pub(crate) remove: Vec<LoginEntry>,
}

/// Plans the login entries; on Windows the tray starts the daemon, so only one of
/// the two Startup entries may stay (ADR-0097 D14).
pub(crate) fn login_plan(facts: &LoginFacts) -> LoginPlan {
    let daemon = daemon_entry(facts.system);
    if !facts.desktop_session {
        return LoginPlan {
            write: vec![daemon],
            remove: Vec::new(),
        };
    }
    match facts.system {
        LoginSystem::Windows => windows_plan(facts),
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

fn windows_plan(facts: &LoginFacts) -> LoginPlan {
    let (keep, drop) = if facts.no_tray {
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
