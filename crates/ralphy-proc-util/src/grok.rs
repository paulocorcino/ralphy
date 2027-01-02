//! The Grok Build facts that the adapter and the daemon share: where the
//! program is, which product it is, and the home Ralphy owns for its runs.
//! They live here because the daemon may not import the adapter (ADR-0032 §10,
//! ADR-0114 D2, D3 and D5).

use std::ffi::OsString;
use std::path::{Path, PathBuf};

use anyhow::Result;

mod plugin;
mod product;

pub use plugin::{
    console_check_hook, console_plugin_dir, hook_entry, prepare_console_plugin, write_plugin,
    PLUGIN_DIR_FLAG,
};
pub use product::{check_product, ProductError};

/// The program that the vendor's own commands start.
const HOST: &str = "agent-host";

/// The commands that start Grok Build. Cursor's own update gave the last two
/// to it, so a name alone proves nothing: see [`check_product`].
const NAMES: [&str; 3] = ["grok", "cursor-agent", "agent"];

/// The variable that names the home folder of Grok Build.
pub const HOME_ENV: &str = "GROK_HOME";

/// The variable that names the sign-in file.
pub const AUTH_PATH_ENV: &str = "GROK_AUTH_PATH";

/// The flag that keeps a session out of the vendor's shared service, where the
/// end of one console stops the work of another.
pub const NO_LEADER: &str = "--no-leader";

/// The folder of the owned home inside the Ralphy folder.
const OWNED_HOME_DIR: &str = "grok-root";

/// Locate the program against the real environment; `None` when Grok Build
/// and the Cursor CLI are both missing.
pub fn locate_grok() -> Option<PathBuf> {
    locate_grok_with(
        std::env::var_os("PATH").as_ref(),
        std::env::var_os("PATHEXT").as_ref(),
        crate::home_dir().as_deref(),
        std::env::var_os("LOCALAPPDATA")
            .map(PathBuf::from)
            .as_deref(),
    )
}

/// [`locate_grok`] over its inputs: the program itself first, then the commands
/// on `PATH`, then the folder of the old Cursor CLI on Windows.
fn locate_grok_with(
    path_var: Option<&OsString>,
    pathext: Option<&OsString>,
    home: Option<&Path>,
    localappdata: Option<&Path>,
) -> Option<PathBuf> {
    let host = home
        .map(|home| home.join(".grok").join("bin").join(host_file()))
        .filter(|path| crate::is_executable_file(path));
    let on_path = || {
        NAMES.iter().find_map(|name| {
            crate::locate_program_with(
                name,
                path_var.cloned(),
                pathext.cloned(),
                home.map(Path::to_path_buf),
            )
        })
    };
    host.or_else(on_path)
        .or_else(|| localappdata.and_then(cursor_shim))
}

fn host_file() -> String {
    format!("{HOST}{}", std::env::consts::EXE_SUFFIX)
}

/// The `.cmd` the Cursor CLI installs in `%LOCALAPPDATA%\cursor-agent`.
fn cursor_shim(localappdata: &Path) -> Option<PathBuf> {
    let shim = localappdata.join("cursor-agent").join("cursor-agent.cmd");
    shim.is_file().then_some(shim)
}

/// The home every run gets in [`HOME_ENV`]: `grok-root` in the Ralphy folder
/// (`RALPHY_DAEMON_DIR`, else `~/.ralphy`), as an absolute path.
pub fn owned_home() -> Result<PathBuf> {
    owned_home_with(std::env::var_os("RALPHY_DAEMON_DIR"), crate::home_dir())
}

/// [`owned_home`] over its inputs.
fn owned_home_with(daemon_dir: Option<OsString>, home: Option<PathBuf>) -> Result<PathBuf> {
    crate::owned::folder(daemon_dir, home, OWNED_HOME_DIR)
}

/// The operator's own sign-in file: what their [`AUTH_PATH_ENV`] names, else
/// `auth.json` in their Grok Build home. Ralphy gives this path to the vendor
/// and never opens the file.
pub fn operator_auth_file() -> Option<PathBuf> {
    std::env::var_os(AUTH_PATH_ENV)
        .map(PathBuf::from)
        .or_else(|| operator_home().map(|home| home.join("auth.json")))
}

/// The operator's own home of Grok Build: what their [`HOME_ENV`] names, else
/// `~/.grok`.
pub fn operator_home() -> Option<PathBuf> {
    std::env::var_os(HOME_ENV)
        .map(PathBuf::from)
        .or_else(|| crate::home_dir().map(|home| home.join(".grok")))
}

#[cfg(test)]
mod tests;
