//! The Telegram notifier slice (ADR-0007): global config store, a blocking Bot
//! API client, and the `ralphy telegram` command group. This is the onboarding
//! and transport spine; the run-time notifier Layer (D1/D6) lands in a later
//! slice.

pub(crate) use ralphy_telegram::client;
pub(crate) mod config;
pub(crate) mod notifier;

use std::io::Write as _;
use std::time::Duration;

use anyhow::{Context, Result};
use clap::Subcommand;

use client::{detect_chat_id, BotClient, UreqTransport};
use config::{effective_token, masked_token, TelegramConfig};

/// The `ralphy telegram` command group (ADR-0007 D2).
#[derive(Subcommand)]
pub(crate) enum TelegramCommand {
    /// Save the bot token, then find your chat when you send `/start` to the
    /// bot.
    Setup {
        /// The bot token from `BotFather`. Default: the `RALPHY_TELEGRAM_TOKEN`
        /// environment variable.
        #[arg(long)]
        token: Option<String>,
    },
    /// Send a test message, to check the token and the chat.
    Test,
    /// Show the chat and part of the token.
    Status,
    /// Remove the Telegram settings.
    Disable,
}

/// How long `setup` polls `getUpdates` for the operator's `/start`.
const SETUP_POLL_ATTEMPTS: u32 = 30;
const SETUP_POLL_INTERVAL: Duration = Duration::from_secs(2);

/// Dispatch a `telegram` subcommand.
pub(crate) fn run(cmd: TelegramCommand) -> Result<()> {
    match cmd {
        TelegramCommand::Setup { token } => setup(token),
        TelegramCommand::Test => test(),
        TelegramCommand::Status => status(),
        TelegramCommand::Disable => disable(),
    }
}

/// Resolve the token to use, preferring `RALPHY_TELEGRAM_TOKEN` over `stored`,
/// erroring with guidance when neither supplies one.
fn require_token(stored: Option<&str>) -> Result<String> {
    effective_token(stored).context(
        "no Telegram token: pass `--token`, set RALPHY_TELEGRAM_TOKEN, or run `telegram setup`",
    )
}

/// The token `setup` checks: the one of `--token`, else the environment's or the one that `load`
/// reads. With `--token` the stored one stays closed, so a token that does not open is replaced.
fn token_for_setup(
    token_arg: Option<String>,
    load: impl FnOnce() -> Result<Option<TelegramConfig>>,
) -> Result<String> {
    match token_arg {
        Some(t) if !t.trim().is_empty() => Ok(t),
        _ => require_token(load()?.as_ref().map(|c| c.token.as_str())),
    }
}

fn setup(token_arg: Option<String>) -> Result<()> {
    let token = token_for_setup(token_arg, config::load)?;
    let client = BotClient::new(UreqTransport::new(token.clone()));
    let me = client
        .get_me()
        .context("getMe failed — check the bot token")?;
    let bot = me
        .get("username")
        .and_then(|v| v.as_str())
        .unwrap_or("your bot");
    outln!("Token accepted for @{bot}.");
    outln!("Now open Telegram and send /start to @{bot}. Waiting…");

    let mut chat_id = None;
    for _ in 0..SETUP_POLL_ATTEMPTS {
        let updates = client.get_updates()?;
        if let Some(id) = detect_chat_id(&updates) {
            chat_id = Some(id);
            break;
        }
        std::thread::sleep(SETUP_POLL_INTERVAL);
    }

    let chat_id = chat_id.context(
        "no /start received in time — re-run `telegram setup` and send /start to the bot",
    )?;
    config::save(&TelegramConfig {
        token,
        chat_id: Some(chat_id),
    })?;
    outln!("Captured chat {chat_id}. Telegram notifications are configured.");
    Ok(())
}

fn test() -> Result<()> {
    let cfg = config::load()?.context("telegram is not configured — run `telegram setup` first")?;
    let chat_id = cfg
        .chat_id
        .context("no chat configured — run `telegram setup` to capture one")?;
    let token = require_token(Some(&cfg.token))?;
    let client = BotClient::new(UreqTransport::new(token));
    client
        .send_message(chat_id, "Ralphy test message ✓")
        .context("sendMessage failed")?;
    outln!("Sent a test message to chat {chat_id}.");
    Ok(())
}

fn status() -> Result<()> {
    outln!("Config file: {}", config::path()?.display());
    match config::load()? {
        None => {
            outln!("Telegram: not configured. Run `telegram setup`.");
        }
        Some(cfg) => {
            let token = effective_token(Some(&cfg.token)).unwrap_or_default();
            match cfg.chat_id {
                Some(id) => outln!("Telegram: configured (chat {id}, notifications on)."),
                None => {
                    writeln!(
                        std::io::stdout(),
                        "Telegram: token stored but no chat captured — run `telegram setup`."
                    )
                    .expect("the report goes to stdout, as println! sent it");
                }
            }
            outln!("Token: {}", masked_token(&token));
        }
    }
    Ok(())
}

fn disable() -> Result<()> {
    // A token that does not open is a bot that was set up.
    let configured = !matches!(config::load(), Ok(None));
    config::delete()?;
    outln!(
        "{}",
        if configured {
            "Telegram config removed."
        } else {
            "Telegram was not configured. Any file left from a setup is removed."
        }
    );
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_setup_with_a_token_leaves_the_stored_one_closed() {
        let closed = || Err(anyhow::anyhow!("the token does not open"));
        let token = token_for_setup(Some("123:new".to_owned()), closed);
        assert_eq!(token.expect("the given token"), "123:new");
        for blank in [None, Some(" ".to_owned())] {
            let error = token_for_setup(blank, closed).expect_err("the stored token is needed");
            assert_eq!(error.to_string(), "the token does not open");
        }
    }
}
