//! The global per-repo events config store `~/.ralphy/events.toml` (ADR-0019).
//!
//! The sink's URL lives per repo in one global TOML file — keyed by the
//! same `owner/repo` slug the usage ledger uses (ADR-0008) — rather than in the
//! per-repo `.ralphy/settings.json`, so the endpoint travels with the operator
//! across every repo and never lands in a committed (well, gitignored) settings
//! file. The tokens of every repo are one sealed file beside it (ADR-0109 D2).
//! Both files are owner-only. `RALPHY_EVENTS_TOKEN` overrides the stored
//! token for a run so a token can be carried without persisting it, mirroring the
//! Telegram store's `RALPHY_TELEGRAM_TOKEN`.

use std::collections::BTreeMap;
use std::path::{Path, PathBuf};

use anyhow::{anyhow, bail, Context, Result};
use ralphy_daemon::sealed::{Secret, Taken, TokenInSettings};
use serde::{Deserialize, Serialize};
use zeroize::Zeroizing;

mod server;
mod update;

pub(crate) use server::Server;

/// Environment variable that overrides the stored per-repo token for a run.
pub(crate) const TOKEN_ENV: &str = "RALPHY_EVENTS_TOKEN";

/// Test/override hook for the store's base directory, mirroring the ledger's
/// `RALPHY_USAGE_DIR` (ADR-0008). When set, `events.toml` lives directly under it.
const DIR_ENV: &str = "RALPHY_EVENTS_DIR";

/// Serializes every test that mutates the process-global `RALPHY_EVENTS_DIR` /
/// `RALPHY_EVENTS_TOKEN` env vars — shared across this module's tests and the
/// `config` command's tests so the two never race on the same store.
#[cfg(test)]
pub(crate) static ENV_LOCK: std::sync::Mutex<()> = std::sync::Mutex::new(());

/// One repo's sink configuration: the endpoint URL and (optionally) the bearer
/// token. Either may be absent — a URL with no token posts without an
/// `Authorization` header.
#[derive(Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub(crate) struct EventsEntry {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub url: Option<String>,
    /// Kept in the sealed file. Settings of an older version hold it, and new
    /// settings never do.
    #[serde(default, skip_serializing)]
    pub token: Option<String>,
}

impl EventsEntry {
    /// Whether the entry holds nothing (both fields cleared) — such an entry is
    /// dropped on `clear` so an empty stanza never lingers.
    fn is_empty(&self) -> bool {
        self.url.is_none() && self.token.is_none()
    }
}

impl std::fmt::Debug for EventsEntry {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("EventsEntry")
            .field("url", &self.url)
            .finish_non_exhaustive()
    }
}

/// The token of each repo that has one, by its slug: the value of the sealed file.
type Tokens = BTreeMap<String, String>;

/// An older version kept the token of each repo in `events.toml` (ADR-0109 D2).
pub(crate) fn tokens_in_settings() -> TokenInSettings {
    TokenInSettings {
        secret: Secret::EventsTokens,
        file: "events.toml".into(),
        take: |settings| {
            let store = EventsStore::parse(settings)?;
            let Some(value) = store.tokens_json()? else {
                return Ok(None);
            };
            let settings = store.settings_text()?;
            Ok(Some(Taken { value, settings }))
        },
    }
}

/// Where the events of a run go.
#[derive(PartialEq, Eq)]
pub(crate) struct Sink {
    pub url: String,
    /// `None` posts with no `Authorization` header.
    pub token: Option<String>,
}

impl std::fmt::Debug for Sink {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("Sink")
            .field("url", &self.url)
            .finish_non_exhaustive()
    }
}

/// The sink of the repo `slug`; `None` when it has no URL. The token of the
/// environment wins, and the stored ones then stay closed.
pub(crate) fn sink_of(slug: &str) -> Result<Option<Sink>> {
    sink_with(slug, EventsStore::join_tokens)
}

/// [`sink_of`], with `join` to open the tokens.
fn sink_with(
    slug: &str,
    mut join: impl FnMut(&mut EventsStore, &Path, &str) -> Result<()>,
) -> Result<Option<Sink>> {
    let (path, settings) = EventsStore::read_settings()?;
    let mut store = EventsStore::parse_file(&path, &settings)?;
    let Some(url) = store.entry(slug).and_then(|entry| entry.url.clone()) else {
        return Ok(None);
    };
    let given = effective_token(None);
    if given.is_none() {
        join(&mut store, &path, &settings)?;
        // A save between the two reads: the token can be of another URL.
        if EventsStore::read_settings()?.1 != settings {
            return sink_with(slug, join);
        }
    }
    let stored = store.entry(slug).and_then(|entry| entry.token.clone());
    let token = given.or(stored);
    Ok(Some(Sink { url, token }))
}

/// What `config get` shows for the repo `slug`: its URL and its masked token. A
/// failure takes the place of the token, so it never reads as a token not set.
pub(crate) fn shown(slug: &str) -> EventsEntry {
    let failed = |e: anyhow::Error| Some(format!("({e:#})"));
    let read = EventsStore::read_settings().and_then(|(path, settings)| {
        let store = EventsStore::parse_file(&path, &settings)?;
        Ok((path, settings, store))
    });
    let (path, settings, mut store) = match read {
        Ok(read) => read,
        Err(e) => {
            return EventsEntry {
                url: None,
                token: failed(e),
            }
        }
    };
    let joined = store.join_tokens(&path, &settings);
    let EventsEntry { url, token } = store.repos.remove(slug).unwrap_or_default();
    let token = match joined {
        Ok(()) => token.as_deref().map(crate::telegram::config::masked_token),
        Err(e) => failed(e),
    };
    EventsEntry { url, token }
}

/// The whole store: one [`EventsEntry`] per repo slug.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub(crate) struct EventsStore {
    #[serde(default)]
    pub repos: BTreeMap<String, EventsEntry>,
}

impl EventsStore {
    /// The store root: `$RALPHY_EVENTS_DIR` when set (tests point it at a temp dir),
    /// else `<home>/.ralphy`. `None` when no home directory can be resolved.
    fn base_dir() -> Option<PathBuf> {
        if let Some(dir) = std::env::var_os(DIR_ENV) {
            return Some(PathBuf::from(dir));
        }
        let home = std::env::var_os("USERPROFILE").or_else(|| std::env::var_os("HOME"))?;
        Some(PathBuf::from(home).join(".ralphy"))
    }

    /// The on-disk path of `events.toml`.
    pub(crate) fn config_path() -> Result<PathBuf> {
        Ok(Self::base_dir()
            .context("could not resolve a home directory for the events store")?
            .join("events.toml"))
    }

    /// The path and the text of `events.toml`, which is empty when no file exists yet.
    fn read_settings() -> Result<(PathBuf, Zeroizing<String>)> {
        let path = Self::config_path()?;
        let text = match std::fs::read_to_string(&path) {
            Ok(text) => text,
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => String::new(),
            Err(e) => return Err(e).with_context(|| format!("reading {}", path.display())),
        };
        Ok((path, Zeroizing::new(text)))
    }

    /// The settings `text`, with each token that an older version left in it. The
    /// error names only a line: the text of that line could be a token.
    fn parse(text: &str) -> Result<EventsStore> {
        toml::from_str(text).map_err(|e: toml::de::Error| {
            let start = e.span().map_or(0, |span| span.start);
            let before = text.get(..start).unwrap_or_default();
            anyhow!("line {} is not valid", before.lines().count().max(1))
        })
    }

    fn parse_file(path: &Path, text: &str) -> Result<EventsStore> {
        Self::parse(text).with_context(|| format!("parsing {}", path.display()))
    }

    /// Load the store from disk, or an empty store when no file exists yet. A
    /// token file that does not open is an error, never a store with no token.
    pub(crate) fn load() -> Result<EventsStore> {
        let (path, settings) = Self::read_settings()?;
        let mut store = Self::parse_file(&path, &settings)?;
        store.join_tokens(&path, &settings)?;
        Ok(store)
    }

    /// Gives each repo the token that the sealed file beside `path` holds, or the
    /// one that `settings`, the text of `path`, still holds.
    fn join_tokens(&mut self, path: &Path, settings: &str) -> Result<()> {
        let folder = path.parent().unwrap_or(Path::new(""));
        let read = |json: &str| serde_json::from_str::<Tokens>(json).ok();
        let tokens = tokens_in_settings().open(folder, settings, read)?;
        for (slug, token) in tokens.unwrap_or_default() {
            self.repos.entry(slug).or_default().token = Some(token);
        }
        Ok(())
    }

    /// The tokens as the sealed file holds them; `None` when no repo has one.
    fn tokens_json(&self) -> Result<Option<Zeroizing<Vec<u8>>>> {
        let tokens: BTreeMap<&str, &str> = self
            .repos
            .iter()
            .filter_map(|(slug, entry)| Some((slug.as_str(), entry.token.as_deref()?)))
            .collect();
        if tokens.is_empty() {
            return Ok(None);
        }
        let json = serde_json::to_vec(&tokens).context("serializing the events tokens")?;
        Ok(Some(Zeroizing::new(json)))
    }

    /// The text of `events.toml`: each repo with a URL, and no token.
    fn settings_text(&self) -> Result<String> {
        let mut settings = self.clone();
        settings.repos.retain(|_, entry| entry.url.is_some());
        toml::to_string_pretty(&settings).context("serializing events store")
    }

    /// Write the store to disk owner-only, creating the base directory.
    pub(crate) fn save(&self) -> Result<()> {
        self.save_to(&Self::config_path()?)
    }

    /// Write the settings to `path` and the tokens to the sealed file beside it,
    /// both owner-only from the moment they exist (ADR-0072 D7).
    fn save_to(&self, path: &Path) -> Result<()> {
        let tokens = self.tokens_json()?;
        let tokens = tokens.as_ref().map(|json| json.as_slice());
        tokens_in_settings().save(path, tokens, Some(&self.settings_text()?))?;
        Ok(())
    }

    /// The entry for `slug`, if any.
    pub(crate) fn entry(&self, slug: &str) -> Option<&EventsEntry> {
        self.repos.get(slug)
    }

    /// Set the endpoint URL for `slug`, creating the entry if absent. The saved
    /// token goes when it was saved for another server, or for none (ADR-0019
    /// §10 E1, E3). `true` when a token was removed.
    pub(crate) fn set_url(&mut self, slug: &str, url: &str) -> Result<bool> {
        let server = Server::of(url)?;
        let entry = self.repos.entry(slug.to_owned()).or_default();
        let before = entry.url.as_deref().and_then(|url| Server::of(url).ok());
        entry.url = Some(url.to_owned());
        Ok(before != Some(server) && entry.token.take().is_some())
    }

    /// Set the bearer token for `slug`, which needs a URL first: the token
    /// belongs to the server of that URL, the one returned (ADR-0019 §10 E3).
    pub(crate) fn set_token(&mut self, slug: &str, token: &str) -> Result<Server> {
        let entry = self.repos.get_mut(slug);
        let Some((entry, url)) = entry.and_then(|e| e.url.clone().map(|url| (e, url))) else {
            bail!(
                "events.token needs an address first: run `ralphy config set events.url <url>`, \
                 then save the token"
            );
        };
        let server = Server::of(&url)?;
        entry.token = Some(token.to_owned());
        Ok(server)
    }

    /// Clear one field (`"url"` or `"token"`) of `slug`'s entry, dropping the entry
    /// entirely once both fields are empty so no vacant stanza lingers. The token
    /// goes with its URL (ADR-0019 §10 E2).
    pub(crate) fn clear(&mut self, slug: &str, field: &str) {
        if let Some(e) = self.repos.get_mut(slug) {
            match field {
                "url" => (e.url, e.token) = (None, None),
                "token" => e.token = None,
                _ => {}
            }
            if e.is_empty() {
                self.repos.remove(slug);
            }
        }
    }

    /// Move `from`'s sink configuration under `to` — the project's key changed
    /// (a remoteless `path-<hash>` that gained a forge remote). An existing
    /// `to` wins and `from` is simply dropped: the operator configured the
    /// forge key deliberately, the hash key by accident of ordering. `false`
    /// when `from` is absent or equals `to`.
    pub(crate) fn rekey(&mut self, from: &str, to: &str) -> bool {
        if from == to {
            return false;
        }
        let Some(entry) = self.repos.remove(from) else {
            return false;
        };
        self.repos.entry(to.to_owned()).or_insert(entry);
        true
    }
}

/// The token a run should use: `RALPHY_EVENTS_TOKEN` when set and non-empty,
/// otherwise the `stored` per-repo token. `None` when neither supplies one.
pub(crate) fn effective_token(stored: Option<&str>) -> Option<String> {
    if let Ok(env) = std::env::var(TOKEN_ENV) {
        if !env.trim().is_empty() {
            return Some(env);
        }
    }
    stored.map(str::to_owned)
}

#[cfg(test)]
mod tests;
