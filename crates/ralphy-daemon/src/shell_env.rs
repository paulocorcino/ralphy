//! The operator's shell environment, which the daemon gives to its children (#1138).

mod cache;
mod format;
#[cfg(unix)]
mod unix;
#[cfg(windows)]
mod windows;

#[cfg(windows)]
pub use cache::use_registry_keys;
pub use cache::{current, start_background, status, ShellEnvState, ShellEnvStatus, ShellVars};
pub use format::{parse_env, print_env};
#[cfg(unix)]
pub use unix::{login_shell_path, resolve_login_shell, LoginShell};
#[cfg(windows)]
pub use windows::{read_registry_env, EnvKeys, Hive, RegistryKey};

/// Set on the shell that resolves the environment, so a profile can tell.
pub const RESOLVING_ENV: &str = "RALPHY_RESOLVING_SHELL_ENV";

/// The names and values the operator's shell ends with.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Resolved {
    pub vars: Vec<(String, String)>,
}

/// Why the shell environment could not be resolved.
#[derive(Debug, thiserror::Error)]
pub enum ResolveError {
    #[error("the shell did not finish in time")]
    Timeout,
    #[error("no login shell was found")]
    NoShell,
    #[error("the shell failed: {0}")]
    ShellFailed(String),
    #[error("the shell printed no environment")]
    NoMarkers,
}
