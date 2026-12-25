//! The Telegram bot, as a leaf crate: a blocking Bot API client and the
//! parsing of the Telegram config it is given. It depends on no other
//! `ralphy-*` crate, and it opens no file (ADR-0109 D3).
#![cfg_attr(
    test,
    expect(
        clippy::disallowed_methods,
        reason = "nextest runs each test in its own process, so a test may change its environment"
    )
)]

pub mod client;
pub mod config;
