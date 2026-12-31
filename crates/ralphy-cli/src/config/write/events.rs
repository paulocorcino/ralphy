//! `events.url` and `events.token`: the global store of the events sink, by the
//! repo's slug (ADR-0019 §5), never `.ralphy/settings.json`.

use anyhow::Result;
use ralphy_core::{git, Workspace};

use crate::events::config::{EventsStore, Server};

/// Save the events key `key` for this repo.
pub(super) fn set(ws: &Workspace, key: &str, value: &str) -> Result<()> {
    let slug = git::project_slug(ws.repo_root());
    if key == "events.token" {
        let server = EventsStore::update(|store| store.set_token(&slug, value))?;
        // Never echo the secret: mask it like `config get`. The server is named because
        // another person can have changed the URL from the page.
        let masked = crate::telegram::config::masked_token(value);
        outln!("{key} = {masked}, sent only to {server}");
        return Ok(());
    }
    let server = Server::of(value)?;
    let token_removed = EventsStore::update(|store| store.set_url(&slug, value))?;
    if let Some(host) = server.cleartext_remote_host() {
        // Warn, never refuse: an `http://` sink on a LAN is the operator's call
        // (ADR-0032 amendment, audit F6/F14).
        outln!(
            "warning: events.url is plain http — the events bearer will travel \
             in cleartext to {host}"
        );
    }
    outln!("{key} = {value}");
    if token_removed {
        outln!(
            "events.token: removed, because it was saved for another server. Save the token \
             of this one with `ralphy config set events.token <token>`"
        );
    }
    Ok(())
}

/// Clear the events key `key` for this repo; the URL takes its token with it.
pub(super) fn unset(ws: &Workspace, key: &str) -> Result<()> {
    let slug = git::project_slug(ws.repo_root());
    // The field name is the key's suffix (`url` / `token`).
    let field = key.split_at("events.".len()).1;
    let had_token = EventsStore::update(|store| {
        let had_token = store
            .entry(&slug)
            .is_some_and(|entry| entry.token.is_some());
        store.clear(&slug, field);
        Ok(had_token)
    })?;
    outln!("{key}: unset");
    if had_token && field == "url" {
        outln!("events.token: removed with its address");
    }
    Ok(())
}
