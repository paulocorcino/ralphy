//! The Telegram config of a daemon store, and the bot that this daemon sends with.

use std::path::{Path, PathBuf};
use std::sync::OnceLock;

use anyhow::{Context, Result};
use ralphy_telegram::config::TelegramConfig;
use zeroize::Zeroizing;

use super::OffReason;
use crate::sealed::{Secret, Taken, TokenInSettings};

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

/// The bot token of an older version is in the settings file; now it has its own file
/// (ADR-0109 D2).
pub(crate) fn token_in_settings() -> TokenInSettings {
    TokenInSettings {
        secret: Secret::TelegramToken,
        file: "telegram.toml".into(),
        take: |settings| {
            let config = TelegramConfig::parse(settings, None)?;
            if config.token.trim().is_empty() {
                return Ok(None);
            }
            Ok(Some(Taken {
                settings: config.settings_text()?,
                value: Zeroizing::new(config.token.into_bytes()),
            }))
        },
    }
}

/// The config whose settings file is `path`, with the token of the file beside it; `None` when
/// there is no settings file. A token in `given` wins, and the stored one then stays closed.
pub fn config_at(path: &Path, given: Option<String>) -> Result<Option<TelegramConfig>> {
    let settings = match std::fs::read_to_string(path) {
        Ok(settings) => Zeroizing::new(settings),
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => return Ok(None),
        Err(e) => return Err(e).with_context(|| format!("reading {}", path.display())),
    };
    let token = if given.is_some() {
        given
    } else {
        let store = path.parent().unwrap_or(Path::new(""));
        token_in_settings().open(store, &settings, |token| Some(token.trim().to_owned()))?
    };
    TelegramConfig::parse(&settings, token)
        .with_context(|| format!("parsing {}", path.display()))
        .map(Some)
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
/// config that cannot be read, or a token that does not open.
pub(crate) fn bot_or_reason(path: &Path) -> Result<Result<Bot, OffReason>> {
    if path.as_os_str().is_empty() {
        return Ok(Err(OffReason::NoStore));
    }
    let Some(config) = config_at(path, env_token())? else {
        return Ok(Err(OffReason::NotSetUp));
    };
    if config.token.trim().is_empty() {
        return Ok(Err(OffReason::NotSetUp));
    }
    let token = config.token;
    Ok(config
        .chat_id
        .map(|chat_id| Bot { token, chat_id })
        .ok_or(OffReason::NoChat))
}

/// `RALPHY_TELEGRAM_TOKEN` as the daemon had it when it started, read once.
/// The config is still read on each call, so `ralphy telegram setup`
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

/// `RALPHY_TELEGRAM_TOKEN` when it was set at boot. A unit test of this crate reads only the
/// stored token, so a developer's real token in the environment never reaches a test.
#[cfg(not(test))]
fn env_token() -> Option<String> {
    ENV_TOKEN.get_or_init(read_env_token).clone()
}

#[cfg(test)]
fn env_token() -> Option<String> {
    None
}
