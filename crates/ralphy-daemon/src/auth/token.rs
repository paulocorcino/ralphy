//! The token store (docs/adr/0032 §4): a mint-once 256-bit access token in
//! the global store, a SEPARATE file from `daemon.toml` so its lifecycle
//! survives a re-`daemon setup`.

use std::path::{Path, PathBuf};

use anyhow::{Context, Result};
use zeroize::Zeroizing;

use crate::sealed::{self, Secret};

/// Env override for the access token: when set non-empty it wins over the
/// on-disk token (a spawned daemon can be handed its token this way). Removed
/// from the process env at boot so no child inherits it
/// (`crate::child_env::take_boot_secrets`).
pub const TOKEN_ENV: &str = "RALPHY_DAEMON_TOKEN";

/// The global daemon store root: `$RALPHY_DAEMON_DIR` when set (tests point it at
/// a temp dir), else `<home>/.ralphy` — the same root as `daemon.toml`, never a
/// repo-local `.ralphy/`. The one env-reading resolver the token/seed/password
/// paths and the security routes share.
pub fn store_dir() -> Result<PathBuf> {
    if let Some(dir) = std::env::var_os("RALPHY_DAEMON_DIR") {
        return Ok(PathBuf::from(dir));
    }
    let home = std::env::var_os("USERPROFILE")
        .or_else(|| std::env::var_os("HOME"))
        .context("could not resolve a home directory for the daemon store")?;
    Ok(PathBuf::from(home).join(".ralphy"))
}

/// The operator's own store: `.ralphy` in the home folder the operating system
/// names (the known folder on Windows), which `USERPROFILE` and `HOME` do not
/// move. `None` when the system names no home folder.
pub fn os_default_store() -> Option<PathBuf> {
    directories::BaseDirs::new().map(|dirs| dirs.home_dir().join(".ralphy"))
}

/// Whether two folders are the same folder. A folder that cannot be resolved
/// (it does not exist yet) is the same as no other.
pub fn same_dir(a: &Path, b: &Path) -> bool {
    match (std::fs::canonicalize(a), std::fs::canonicalize(b)) {
        (Ok(a), Ok(b)) => a == b,
        _ => false,
    }
}

/// The `daemon-token` path inside `dir`. Path-explicit so the security routes and
/// tests can point it at a temp dir without touching the process-global env.
pub fn token_path_in(dir: &Path) -> PathBuf {
    Secret::DaemonToken.path_in(dir)
}

/// The production path of `daemon-token`. Mirrors `identity::daemon_toml_path`.
pub fn token_path() -> Result<PathBuf> {
    Ok(token_path_in(&store_dir()?))
}

/// Load the token from `path`, or `Ok(None)` when the file does not exist yet
/// (an un-minted token). Trims a trailing newline so an editor-touched file
/// still compares equal.
pub fn load_token_from(path: &Path) -> Result<Option<String>> {
    let token = sealed::open_text(path, &Secret::DaemonToken, |text| Some(trimmed(text)))?;
    Ok(token)
}

fn trimmed(text: &str) -> String {
    text.trim_end_matches(['\r', '\n']).to_owned()
}

/// Write `token` to `path` owner-only, creating the parent directory.
pub fn save_token_to(token: &str, path: &Path) -> Result<()> {
    sealed::seal_owner_only_at(path, &Secret::DaemonToken, token.as_bytes())?;
    Ok(())
}

/// Generate a fresh access token: 32 CSPRNG bytes (256 bits) hex-encoded to 64
/// chars. No `hex` crate.
///
/// # Panics
///
/// When the OS random source is not available.
pub fn generate_token() -> String {
    let mut bytes = [0u8; 32];
    getrandom::fill(&mut bytes).expect("the OS CSPRNG must be available to mint a token");
    crate::lower_hex(&bytes)
}

/// Replace the access token of the store `dir`, and record it, so the daemon does not replace
/// it once more after the first sealing.
pub fn rotate_token_in(dir: &Path) -> Result<()> {
    crate::routes::remint_token_at(dir)
}

/// Mint-once at `path`: return the existing token with `false`, or generate,
/// save, and return a fresh one with `true`. The `bool` is "was newly minted",
/// so `daemon setup` can show it exactly once.
pub fn ensure_token_at(path: &Path) -> Result<(String, bool)> {
    let secret = Secret::DaemonToken;
    let mint = || Zeroizing::new(generate_token().into_bytes());
    let parse = |text: &str| Some(trimmed(text));
    Ok(sealed::open_or_mint_text(path, &secret, mint, parse)?)
}

/// Load the current access token from its production path.
pub fn load_token() -> Result<Option<String>> {
    load_token_from(&token_path()?)
}

/// The token that a command on this computer sends to the daemon of `store`, only when that
/// daemon asks for one on 127.0.0.1. In any other case `None`, and the stored token stays closed.
pub fn loopback_token(store: &Path) -> Result<Option<String>> {
    if !super::boot::loopback_asks_for_the_token(store)? {
        return Ok(None);
    }
    stored_token(store)
}

/// The token of the daemon of `store`, also when its policy asks for none: a daemon that runs
/// with an older policy still asks for it. [`TOKEN_ENV`] wins.
pub fn stored_token(store: &Path) -> Result<Option<String>> {
    match env_token() {
        Some(token) => Ok(Some(token)),
        None => load_token_from(&token_path_in(store)),
    }
}

/// The non-empty value of [`TOKEN_ENV`] in this process's environment.
pub fn env_token() -> Option<String> {
    std::env::var_os(TOKEN_ENV)
        .map(|v| v.to_string_lossy().into_owned())
        .filter(|v| !v.is_empty())
}

/// The token of the daemon: a non-empty [`TOKEN_ENV`] value wins, else the on-disk token. The
/// daemon reads that value at boot, before it removes it from its environment.
pub fn effective_token_from(env_token: Option<String>) -> Result<Option<String>> {
    match env_token.filter(|v| !v.is_empty()) {
        Some(v) => Ok(Some(v)),
        None => load_token(),
    }
}

#[cfg(test)]
mod tests;
