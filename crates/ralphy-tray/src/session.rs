//! Whether this session can show a tray: a desktop, not SSH, not WSL (ADR-0097 D9).

use std::fmt;

/// The system the tray runs on.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum System {
    Windows,
    Linux,
    Macos,
}

impl System {
    pub(crate) fn current() -> Self {
        if cfg!(windows) {
            System::Windows
        } else if cfg!(target_os = "macos") {
            System::Macos
        } else {
            System::Linux
        }
    }
}

/// The facts of the environment that decide whether a tray can show.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct SessionFacts {
    pub system: System,
    /// `SSH_CONNECTION`, `SSH_CLIENT` or `SSH_TTY` is set.
    pub ssh: bool,
    /// Linux runs inside WSL.
    pub wsl: bool,
    /// `DISPLAY` or `WAYLAND_DISPLAY` is set.
    pub display: bool,
}

impl SessionFacts {
    /// The facts of this process.
    pub fn from_env() -> Self {
        let set = |name: &str| std::env::var_os(name).is_some_and(|value| !value.is_empty());
        let system = System::current();
        Self {
            system,
            ssh: ["SSH_CONNECTION", "SSH_CLIENT", "SSH_TTY"]
                .into_iter()
                .any(set),
            wsl: system == System::Linux && (set("WSL_DISTRO_NAME") || kernel_is_microsoft()),
            display: set("DISPLAY") || set("WAYLAND_DISPLAY"),
        }
    }
}

fn kernel_is_microsoft() -> bool {
    match std::fs::read_to_string("/proc/sys/kernel/osrelease") {
        Ok(release) => release.to_ascii_lowercase().contains("microsoft"),
        Err(e) => {
            tracing::debug!("cannot read the kernel release: {e}");
            false
        }
    }
}

/// Why this session shows no tray.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum NoDesktop {
    Ssh,
    Wsl,
    NoDisplay,
}

impl fmt::Display for NoDesktop {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        let why = match self {
            NoDesktop::Ssh => "the Ralphy icon needs a desktop session, and this is an SSH session",
            NoDesktop::Wsl => "the Ralphy icon does not show inside WSL",
            NoDesktop::NoDisplay => {
                "the Ralphy icon needs a desktop session, \
                 and DISPLAY and WAYLAND_DISPLAY are not set"
            }
        };
        write!(
            f,
            "{why}: run `ralphy daemon` to run Ralphy without the icon"
        )
    }
}

impl std::error::Error for NoDesktop {}

/// `Ok` when the session can show a tray, else why it cannot.
pub fn desktop_session(facts: &SessionFacts) -> Result<(), NoDesktop> {
    if facts.ssh {
        Err(NoDesktop::Ssh)
    } else if facts.wsl {
        Err(NoDesktop::Wsl)
    } else if facts.system == System::Linux && !facts.display {
        Err(NoDesktop::NoDisplay)
    } else {
        Ok(())
    }
}

#[cfg(test)]
mod tests;
