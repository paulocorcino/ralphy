//! Reading the Telegram config (ADR-0007 D2, amendment of 2026-11-03).
//!
//! The settings file holds the auto-detected `chat_id`, and a sealed file
//! beside it holds the bot token (ADR-0109 D2). Both live in the daemon store,
//! which this crate does not know: `ralphy_daemon::telegram_state` reads and
//! writes them, and this crate parses the text it is given (ADR-0109 D3).
//! [`legacy_path`] is where the settings lived before, kept so they can be
//! copied into the store once. The environment variable
//! `RALPHY_TELEGRAM_TOKEN` overrides the stored token so a run can carry a
//! token without persisting it.

use std::path::PathBuf;

use anyhow::{anyhow, Context, Result};
use directories::ProjectDirs;
use serde::{Deserialize, Serialize};

/// Environment variable that overrides the stored bot token.
pub const TOKEN_ENV: &str = "RALPHY_TELEGRAM_TOKEN";

/// The Telegram configuration: the bot token and, once `setup` has captured
/// it, the chat the notifier posts to.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct TelegramConfig {
    /// The bot token issued by `BotFather`; empty when there is none. Settings
    /// of an older version hold it, and new settings never do.
    #[serde(default, skip_serializing)]
    pub token: String,
    /// The chat the bot posts to, auto-detected from an inbound `/start`. `None`
    /// until `setup` captures it.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub chat_id: Option<i64>,
}

/// Where the config lived before it moved into the daemon store:
/// `config.toml` in the folder `directories` names (`~/.config/ralphy`;
/// `%APPDATA%\ralphy\config` on Windows). Only the one-time copy reads it.
pub fn legacy_path() -> Result<PathBuf> {
    let dirs = ProjectDirs::from("", "", "ralphy")
        .context("could not resolve a config directory for ralphy")?;
    Ok(dirs.config_dir().join("config.toml"))
}

impl TelegramConfig {
    /// The config of the settings `text`. `token` is the token of its own file;
    /// `None` keeps the one that an older version left in `text`. The error
    /// names only a line: the text of that line could be the token.
    pub fn parse(text: &str, token: Option<String>) -> Result<TelegramConfig> {
        let mut config: TelegramConfig = toml::from_str(text).map_err(|e| not_valid(text, &e))?;
        if let Some(token) = token {
            config.token = token;
        }
        Ok(config)
    }

    /// The text of the settings file: this config with no token.
    pub fn settings_text(&self) -> Result<String> {
        toml::to_string_pretty(self).context("serializing the Telegram settings")
    }
}

fn not_valid(text: &str, error: &toml::de::Error) -> anyhow::Error {
    let before = error.span().and_then(|span| text.get(..span.start));
    match before {
        Some(before) => anyhow!("line {} is not valid", before.matches('\n').count() + 1),
        None => anyhow!("it is not valid"),
    }
}

/// The token a run should use: `RALPHY_TELEGRAM_TOKEN` when set and non-empty,
/// otherwise the stored token. `None` when neither supplies one; an empty
/// stored token is none.
pub fn effective_token(stored: Option<&str>) -> Option<String> {
    if let Ok(env) = std::env::var(TOKEN_ENV) {
        if !env.trim().is_empty() {
            return Some(env);
        }
    }
    stored
        .filter(|token| !token.trim().is_empty())
        .map(str::to_owned)
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::Mutex;

    /// Guard the shared process env: the two env tests never race.
    static ENV_LOCK: Mutex<()> = Mutex::new(());

    #[test]
    fn a_parse_error_names_the_line_and_quotes_nothing() {
        let error = TelegramConfig::parse("chat_id = 42\ntoken = 123:abc\n", None).unwrap_err();
        assert_eq!(format!("{error:#}"), "line 2 is not valid");
    }

    #[test]
    fn effective_token_prefers_env_override() {
        let _g = ENV_LOCK.lock().unwrap();
        std::env::set_var(TOKEN_ENV, "from-env");
        let got = effective_token(Some("stored"));
        std::env::remove_var(TOKEN_ENV);
        assert_eq!(got.as_deref(), Some("from-env"));
    }

    #[test]
    fn effective_token_falls_back_to_stored() {
        let _g = ENV_LOCK.lock().unwrap();
        std::env::remove_var(TOKEN_ENV);
        assert_eq!(effective_token(Some("stored")).as_deref(), Some("stored"));
        assert_eq!(effective_token(None), None);
        assert_eq!(effective_token(Some(" ")), None);
        // An empty env var is ignored, not treated as a token.
        std::env::set_var(TOKEN_ENV, "   ");
        let got = effective_token(Some("stored"));
        std::env::remove_var(TOKEN_ENV);
        assert_eq!(got.as_deref(), Some("stored"));
    }
}
