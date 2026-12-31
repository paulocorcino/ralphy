use super::*;

/// Both files are owner-only on every platform: a protected DACL on Windows,
/// mode `0o600` elsewhere.
#[test]
fn the_saved_store_is_owner_only() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("ralphy").join("events.toml");
    let mut store = EventsStore::default();
    store.set_url("o/r", "http://a/hook").unwrap();
    store.set_token("o/r", "secret").unwrap();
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
    store.set_url("o/r", "http://example/hook").unwrap();
    store.set_token("o/r", "sekret").unwrap();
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
    store.set_url("path-abc", "http://example/hook").unwrap();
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
    both.set_url("path-abc", "http://old").unwrap();
    both.set_token("path-abc", "of-old").unwrap();
    both.set_url("o/r", "http://kept").unwrap();
    assert!(both.rekey("path-abc", "o/r"));
    assert_eq!(both.repos.len(), 1);
    let kept = both.entry("o/r").unwrap();
    assert_eq!(kept.url.as_deref(), Some("http://kept"));
    assert_eq!(
        kept.token, None,
        "the token of the other URL is not joined to it"
    );
}

/// Saves `url` for `o/r` over a store with a token for `http://a`, as two runs
/// of the CLI would, and gives the sink of the next run.
fn sink_after(url: &str) -> Sink {
    EventsStore::update(|store| {
        store.clear("o/r", "url");
        store.set_url("o/r", "http://a/hook")?;
        store.set_token("o/r", "sekret")?;
        Ok(())
    })
    .unwrap();
    EventsStore::update(|store| store.set_url("o/r", url)).unwrap();
    sink_of("o/r").unwrap().unwrap()
}

#[test]
fn a_saved_token_never_goes_to_another_server() {
    in_store(|_| {
        let same = sink_after("http://A:80/other?x=1");
        assert_eq!(
            same.token.as_deref(),
            Some("sekret"),
            "only the path changed"
        );
        for url in ["http://b/hook", "https://a/hook", "http://a:81/hook"] {
            let sink = sink_after(url);
            assert_eq!((sink.url.as_str(), sink.token), (url, None));
        }
    });
}

#[test]
fn an_unset_url_takes_the_token_with_it() {
    in_store(|_| {
        sink_after("http://a/hook");
        EventsStore::update(|store| {
            store.clear("o/r", "url");
            Ok(())
        })
        .unwrap();
        assert!(EventsStore::load().unwrap().repos.is_empty());
    });
}

#[test]
fn a_token_needs_a_url_first() {
    in_store(|dir| {
        let saved = EventsStore::update(|store| store.set_token("o/r", "sekret"));
        let error = saved.unwrap_err().to_string();
        assert!(error.contains("ralphy config set events.url"), "{error}");
        assert!(!dir.join("events.toml").exists(), "nothing is saved");

        // An older version saved this one with no URL.
        std::fs::write(dir.join("events.toml"), OLD).unwrap();
        EventsStore::update(|store| store.set_token("o/s", "new")).unwrap_err();
        let removed = EventsStore::update(|store| store.set_url("o/s", "http://b/hook"));
        assert!(removed.unwrap(), "the token of no server is removed");
        assert_eq!(sink_of("o/s").unwrap().unwrap().token, None);
    });
}

#[test]
fn a_url_that_is_refused_changes_nothing() {
    in_store(|_| {
        let before = sink_after("http://a/hook");
        EventsStore::update(|store| store.set_url("o/r", "evil")).unwrap_err();
        assert_eq!(sink_of("o/r").unwrap(), Some(before));
    });
}

/// The token goes before the URL is written, so a save that stops between the
/// two files never leaves the old token with the new URL.
#[test]
fn a_save_that_stops_half_way_keeps_the_token_from_the_new_server() {
    in_store(|dir| {
        sink_after("http://a/hook");
        let file = dir.join("events.toml");
        let mut store = EventsStore::load().unwrap();
        store.set_url("o/r", "http://b/hook").unwrap();
        // A folder in the place of the settings: the write of the URL fails.
        let kept = std::fs::read_to_string(&file).unwrap();
        std::fs::remove_file(&file).unwrap();
        std::fs::create_dir(&file).unwrap();
        store.save().unwrap_err();
        std::fs::remove_dir(&file).unwrap();
        std::fs::write(&file, kept).unwrap();
        let sink = sink_of("o/r").unwrap().unwrap();
        assert_eq!((sink.url.as_str(), sink.token), ("http://a/hook", None));
    });
}

#[test]
fn the_token_of_the_environment_follows_a_changed_url() {
    in_store(|_| {
        std::env::set_var(TOKEN_ENV, "from-env");
        let sink = sink_after("http://b/hook");
        assert_eq!(sink.token.as_deref(), Some("from-env"));
    });
}

#[test]
fn a_save_between_the_two_reads_never_pairs_a_token_with_another_url() {
    in_store(|_| {
        sink_after("http://a/hook");
        let mut saves = 0;
        let sink = sink_with("o/r", |store, path, settings| {
            if saves == 0 {
                EventsStore::update(|store| {
                    store.set_url("o/r", "http://b/hook")?;
                    store.set_token("o/r", "of-b")
                })?;
            }
            saves += 1;
            store.join_tokens(path, settings)
        });
        let sink = sink.unwrap().unwrap();
        assert_eq!(sink.url, "http://b/hook");
        assert_eq!(sink.token.as_deref(), Some("of-b"));
    });
}
