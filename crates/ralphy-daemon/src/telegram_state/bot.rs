//! The Telegram config of a daemon store, and the bot that this daemon sends with.

use std::path::{Path, PathBuf};
use std::sync::OnceLock;

use anyhow::Result;
use ralphy_telegram::config::TelegramConfig;

use super::OffReason;

/// The Telegram config of the store `store`: one file for the daemon, its runs
/// and `ralphy telegram` (ADR-0007 D2, amendment of 2026-11-03). A scratch
/// store has no bot because it has no such file.
pub fn config_path_in(store: &Path) -> PathBuf {
    store.join("telegram.toml")
}

/// The Telegram config of this machine's daemon store (`auth::store_dir`).
pub fn config_path() -> Result<PathBuf> {
    Ok(config_path_in(&crate::auth::store_dir()?))
}

/// The bot this daemon sends with. It has no `Debug`: the token never goes
/// into a log (ADR-0072 D7).
pub struct Bot {
    pub(crate) token: String,
    pub(crate) chat_id: i64,
}

impl std::fmt::Debug for Bot {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("Bot")
            .field("chat_id", &self.chat_id)
            .finish_non_exhaustive()
    }
}

/// The bot of the config at `path`, when it can send: a token (the
/// environment's, or the file's) and a chat. An empty path is no config, so
/// a daemon built with no config path sends nothing.
pub fn bot_at(path: &Path) -> Result<Option<Bot>> {
    Ok(bot_or_reason(path)?.ok())
}

/// The bot of the config at `path`, or why there is none. The error is a
/// config that cannot be read.
pub(crate) fn bot_or_reason(path: &Path) -> Result<Result<Bot, OffReason>> {
    if path.as_os_str().is_empty() {
        return Ok(Err(OffReason::NoStore));
    }
    let Some(config) = TelegramConfig::load_from(path)? else {
        return Ok(Err(OffReason::NotSetUp));
    };
    let Some(chat_id) = config.chat_id else {
        return Ok(Err(OffReason::NoChat));
    };
    Ok(token_of(&config.token)
        .filter(|token| !token.trim().is_empty())
        .map(|token| Bot { token, chat_id })
        .ok_or(OffReason::NotSetUp))
}

/// `RALPHY_TELEGRAM_TOKEN` as the daemon had it when it started, read once.
/// The config file is still read on each call, so `ralphy telegram setup`
/// while the daemon runs takes effect; the environment cannot change from
/// outside a running process.
static ENV_TOKEN: OnceLock<Option<String>> = OnceLock::new();

/// Read `RALPHY_TELEGRAM_TOKEN` now and keep it. The boot path calls it
/// before the daemon serves; a later call keeps the first value.
pub fn capture_env_token() {
    ENV_TOKEN.get_or_init(read_env_token);
}

/// The non-blank value of `RALPHY_TELEGRAM_TOKEN`, if any.
fn read_env_token() -> Option<String> {
    std::env::var(ralphy_telegram::config::TOKEN_ENV)
        .ok()
        .filter(|token| !token.trim().is_empty())
}

/// The token of a config: `RALPHY_TELEGRAM_TOKEN` when it was set at boot,
/// else the file's. A unit test of this crate reads only the file's, so a
/// developer's real token in the environment never reaches a test.
#[cfg(not(test))]
fn token_of(stored: &str) -> Option<String> {
    ENV_TOKEN
        .get_or_init(read_env_token)
        .clone()
        .or_else(|| Some(stored.to_owned()))
}

/// [`token_of`] in a unit test: the file's token only.
#[cfg(test)]
#[expect(
    clippy::unnecessary_wraps,
    reason = "it stands in for the production `token_of`, which can find no token"
)]
fn token_of(stored: &str) -> Option<String> {
    Some(stored.to_owned())
}
