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

use anyhow::{anyhow, Context, Result};
use ralphy_daemon::sealed::{Secret, Taken, TokenInSettings};
use serde::{Deserialize, Serialize};
use zeroize::Zeroizing;

mod update;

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
    let (path, settings) = EventsStore::read_settings()?;
    let mut store = EventsStore::parse_file(&path, &settings)?;
    let Some(url) = store.entry(slug).and_then(|entry| entry.url.clone()) else {
        return Ok(None);
    };
    let given = effective_token(None);
    if given.is_none() {
        store.join_tokens(&path, &settings)?;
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
            self.set_token(&slug, &token);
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

    /// Set the endpoint URL for `slug`, creating the entry if absent.
    pub(crate) fn set_url(&mut self, slug: &str, url: &str) {
        self.repos.entry(slug.to_owned()).or_default().url = Some(url.to_owned());
    }

    /// Set the bearer token for `slug`, creating the entry if absent.
    pub(crate) fn set_token(&mut self, slug: &str, token: &str) {
        self.repos.entry(slug.to_owned()).or_default().token = Some(token.to_owned());
    }

    /// Clear one field (`"url"` or `"token"`) of `slug`'s entry, dropping the entry
    /// entirely once both fields are empty so no vacant stanza lingers.
    pub(crate) fn clear(&mut self, slug: &str, field: &str) {
        if let Some(e) = self.repos.get_mut(slug) {
            match field {
                "url" => e.url = None,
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
mod tests {
    use super::*;

    /// Both files are owner-only on every platform: a protected DACL on Windows,
    /// mode `0o600` elsewhere.
    #[test]
    fn the_saved_store_is_owner_only() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("ralphy").join("events.toml");
        let mut store = EventsStore::default();
        store.set_token("o/r", "secret");
        store.save_to(&path).unwrap();
        assert!(ralphy_daemon::owner_only::is_owner_only(&path).unwrap());
        let tokens = Secret::EventsTokens.path_in(path.parent().unwrap());
        assert!(ralphy_daemon::owner_only::is_owner_only(&tokens).unwrap());
        assert_eq!(std::fs::read(&tokens).unwrap(), br#"{"o/r":"secret"}"#);
    }

    /// The daemon removes this variable from each child by its own copy of
    /// the name, so the two names must agree.
    #[test]
    fn the_daemon_removes_the_events_token_by_this_name() {
        assert_eq!(ralphy_daemon::child_env::EVENTS_TOKEN_ENV, TOKEN_ENV);
        assert!(ralphy_daemon::child_env::SECRET_ENV.contains(&TOKEN_ENV));
    }
    use std::sync::atomic::{AtomicU32, Ordering};

    static N: AtomicU32 = AtomicU32::new(0);

    fn temp_dir() -> PathBuf {
        std::env::temp_dir().join(format!(
            "ralphy-events-{}-{}",
            std::process::id(),
            N.fetch_add(1, Ordering::Relaxed)
        ))
    }

    #[test]
    fn round_trips_slug_entry_and_env_override_wins() {
        let _g = ENV_LOCK.lock().unwrap();
        let dir = temp_dir();
        std::env::set_var(DIR_ENV, &dir);
        std::env::remove_var(TOKEN_ENV);

        // Set url + token for a slug, save, reload, and read the entry back.
        let mut store = EventsStore::load().unwrap();
        store.set_url("o/r", "http://example/hook");
        store.set_token("o/r", "sekret");
        store.save().unwrap();

        let back = EventsStore::load().unwrap();
        let entry = back.entry("o/r").expect("entry present");
        assert_eq!(entry.url.as_deref(), Some("http://example/hook"));
        assert_eq!(entry.token.as_deref(), Some("sekret"));

        // effective_token: the stored token when no env override.
        assert_eq!(
            effective_token(entry.token.as_deref()).as_deref(),
            Some("sekret")
        );
        // The env var overrides the stored token for a run.
        std::env::set_var(TOKEN_ENV, "from-env");
        assert_eq!(
            effective_token(entry.token.as_deref()).as_deref(),
            Some("from-env")
        );
        // An empty env var is ignored, falling back to the stored token.
        std::env::set_var(TOKEN_ENV, "   ");
        assert_eq!(
            effective_token(entry.token.as_deref()).as_deref(),
            Some("sekret")
        );

        // clear drops fields and, once empty, the whole entry.
        let mut store = back.clone();
        store.clear("o/r", "token");
        assert!(store.entry("o/r").unwrap().token.is_none());
        store.clear("o/r", "url");
        assert!(store.entry("o/r").is_none(), "empty entry is dropped");

        std::env::remove_var(TOKEN_ENV);
        std::env::remove_var(DIR_ENV);
        #[expect(clippy::unused_result_ok, reason = "the scratch directory may be gone")]
        std::fs::remove_dir_all(&dir).ok();
    }

    /// Runs `check` on an events store in a scratch folder, with no token in the
    /// environment.
    fn in_store(check: impl FnOnce(&Path)) {
        let _g = ENV_LOCK
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner);
        let dir = tempfile::tempdir().unwrap();
        std::env::set_var(DIR_ENV, dir.path());
        std::env::remove_var(TOKEN_ENV);
        check(dir.path());
        std::env::remove_var(TOKEN_ENV);
        std::env::remove_var(DIR_ENV);
    }

    const OLD: &str = "[repos.\"o/r\"]\nurl = \"http://a/hook\"\ntoken = \"sekret\"\n\
                       [repos.\"o/s\"]\ntoken = \"other\"\n";

    #[test]
    fn the_events_file_keeps_its_urls_and_no_token() {
        in_store(|dir| {
            let file = dir.join("events.toml");
            std::fs::write(&file, OLD).unwrap();
            // Before the first sealing, a run reads the token where it is.
            let sink = sink_of("o/r").unwrap().unwrap();
            assert_eq!(sink.token.as_deref(), Some("sekret"));

            let result = ralphy_daemon::sealed::first_sealing(dir, &[tokens_in_settings()]);
            assert!(result.closed.is_empty(), "{:?}", result.closed);
            let kept = "[repos.\"o/r\"]\nurl = \"http://a/hook\"\n";
            assert_eq!(std::fs::read_to_string(&file).unwrap(), kept);
            let store = EventsStore::load().unwrap();
            assert_eq!(store, EventsStore::parse(OLD).unwrap(), "nothing is lost");

            store.save().unwrap();
            assert_eq!(std::fs::read_to_string(&file).unwrap(), kept);
            assert_eq!(format!("{sink:?}"), "Sink { url: \"http://a/hook\", .. }");
            assert_eq!(sink_of("o/r").unwrap(), Some(sink));
        });
    }

    #[test]
    fn a_closed_events_token_is_not_an_absent_sink() {
        in_store(|dir| {
            std::fs::write(
                dir.join("events.toml"),
                "[repos.\"o/r\"]\nurl = \"http://a/hook\"\n",
            )
            .unwrap();
            let tokens = Secret::EventsTokens.path_in(dir);
            std::fs::write(&tokens, b"RALPHY-SEALED 1\n").unwrap();
            let named = "the list of events tokens cannot be used: ";
            let error = sink_of("o/r").unwrap_err().to_string();
            assert!(error.starts_with(named), "{error}");
            let error = EventsStore::load().unwrap_err().to_string();
            assert!(error.starts_with(named), "{error}");
            assert_eq!(sink_of("no/url").unwrap(), None, "it needs no token");

            let shown = shown("o/r");
            assert_eq!(shown.url.as_deref(), Some("http://a/hook"));
            assert!(shown.token.unwrap().contains(named), "not \"not set\"");

            std::env::set_var(TOKEN_ENV, "from-env");
            let sink = sink_of("o/r").unwrap().unwrap();
            assert_eq!(sink.token.as_deref(), Some("from-env"));
        });
    }

    #[test]
    fn a_parse_error_quotes_no_token() {
        let error = EventsStore::parse("[repos.\"o/r\"]\ntoken = sekret\n").unwrap_err();
        assert_eq!(format!("{error:#}"), "line 2 is not valid");
    }

    #[test]
    fn rekey_moves_entry_and_keeps_an_existing_target() {
        // Pure: no env, no disk.
        let mut store = EventsStore::default();
        store.set_url("path-abc", "http://example/hook");
        assert!(store.rekey("path-abc", "o/r"));
        assert!(store.entry("path-abc").is_none());
        assert_eq!(
            store.entry("o/r").unwrap().url.as_deref(),
            Some("http://example/hook")
        );
        assert!(
            !store.rekey("path-abc", "o/r"),
            "absent source moves nothing"
        );
        assert!(!store.rekey("o/r", "o/r"), "same key moves nothing");

        let mut both = EventsStore::default();
        both.set_url("path-abc", "http://old");
        both.set_url("o/r", "http://kept");
        assert!(both.rekey("path-abc", "o/r"));
        assert_eq!(both.repos.len(), 1);
        assert_eq!(
            both.entry("o/r").unwrap().url.as_deref(),
            Some("http://kept")
        );
    }
}
