//! The move of a secret out of the settings file where an older version kept it.

use super::*;
use crate::sealed::{first_sealing, keep_standing, Taken, KEPT};

const EVENTS: &str = "url = \"https://example.com\"\nkey = \"abc\"\n";

/// A settings file of another crate, as the composition root names it: its secret is `key`.
fn events_tokens() -> TokenInSettings {
    TokenInSettings {
        secret: Secret::EventsTokens,
        file: "events.toml".into(),
        take: |text| {
            let mut table: toml::Table = text.parse()?;
            Ok(table.remove("key").map(|key| Taken {
                value: Zeroizing::new(key.as_str().unwrap_or_default().as_bytes().to_vec()),
                settings: table.to_string(),
            }))
        },
    }
}

/// A store as an older version left it: both secrets only in their settings files.
fn old_store() -> tempfile::TempDir {
    let store = tempfile::tempdir().unwrap();
    std::fs::write(store.path().join("telegram.toml"), BOT).unwrap();
    std::fs::write(store.path().join("events.toml"), EVENTS).unwrap();
    store
}

/// The daemon's own places and `events_tokens`, with no outside step.
fn seal(store: &Path, reached: &mut dyn FnMut()) -> FirstSealing {
    let host = Host {
        mechanisms: &[],
        delete_old_telegram_config: &|_| Ok(()),
        in_settings: &[token_in_settings(), events_tokens()],
        add_passphrase: &no_old_key,
    };
    run(store, &host, reached)
}

fn text_of(store: &Path, file: &str) -> String {
    std::fs::read_to_string(store.join(file)).unwrap()
}

#[track_caller]
fn assert_moved(store: &Path) {
    let moved = [
        (Secret::TelegramToken, "123:abc", "telegram.toml"),
        (Secret::EventsTokens, "abc", "events.toml"),
    ];
    for (secret, value, settings) in moved {
        assert!(is_sealed_at(&secret.path_in(store)).is_ok_and(|sealed| sealed));
        let kept = open_sealed(store, &secret).unwrap().unwrap();
        assert_eq!(kept.as_slice(), value.as_bytes());
        assert!(!text_of(store, settings).contains("abc"), "{settings}");
    }
    assert_eq!(text_of(store, "telegram.toml"), BOT_SETTINGS);
    assert!(text_of(store, "events.toml").contains("https://example.com"));
}

/// The run stops between the two writes: the token is then in both files.
#[test]
fn a_token_in_both_files_leaves_the_settings() {
    let store = old_store();
    let store = store.path();
    let mut both = false;
    let stopped = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
        seal(store, &mut || {
            both = Secret::TelegramToken.path_in(store).exists();
            if both {
                std::panic::resume_unwind(Box::new("stopped"));
            }
        })
    }));
    assert!(stopped.is_err());
    assert_eq!(text_of(store, "telegram.toml"), BOT, "the settings go last");
    assert!(open_sealed(store, &Secret::TelegramToken)
        .unwrap()
        .is_some());
    assert_all_done(&seal(store, &mut || {}));
    assert_moved(store);
}

/// The store was sealed by a version that did not know the two kinds.
#[test]
fn a_new_kind_is_sealed_in_a_sealed_store() {
    let store = tempfile::tempdir().unwrap();
    let store = store.path();
    seal_owner_only(store, &Secret::DaemonToken, b"a token").unwrap();
    assert_all_done(&seal(store, &mut || {}));
    let path = store.join("sealing.json");
    let mut record: serde_json::Value =
        serde_json::from_slice(&std::fs::read(&path).unwrap()).unwrap();
    for kind in ["telegram-token", "events-tokens"] {
        record["secrets"]
            .as_object_mut()
            .unwrap()
            .remove(kind)
            .unwrap();
    }
    std::fs::write(&path, record.to_string()).unwrap();
    let token = std::fs::read(Secret::DaemonToken.path_in(store)).unwrap();
    std::fs::write(store.join("telegram.toml"), BOT).unwrap();
    std::fs::write(store.join("events.toml"), EVENTS).unwrap();

    assert_all_done(&seal(store, &mut || {}));
    assert_moved(store);
    let after = std::fs::read(Secret::DaemonToken.path_in(store)).unwrap();
    assert_eq!(after, token, "a sealed secret is not written again");
    let record = std::fs::read_to_string(&path).unwrap();
    assert!(record.contains("telegram-token") && record.contains("events-tokens"));
}

/// Neither value is lost, and the operator is told where the second one is.
#[test]
fn two_different_values_are_both_kept() {
    let store = old_store();
    let store = store.path();
    seal_owner_only(store, &Secret::TelegramToken, b"999:other").unwrap();
    let result = seal(store, &mut || {});
    let [closed] = result.closed.as_slice() else {
        panic!("one secret, not {:?}", result.closed);
    };
    assert!(matches!(&closed.reason, Reason::LeftInSettings(file) if file == "telegram.toml"));
    let advice = closed.advice();
    assert!(
        advice.contains("Remove the token from the file telegram.toml"),
        "{advice}"
    );
    assert!(
        !advice.contains("abc") && !advice.contains("999"),
        "{advice}"
    );
    assert_eq!(text_of(store, "telegram.toml"), BOT);
    let kept = open_sealed(store, &Secret::TelegramToken).unwrap().unwrap();
    assert_eq!(kept.as_slice(), b"999:other");
}

/// The daemon lists it, and an open of the other file does not take it off the list.
#[test]
fn settings_that_do_not_read_keep_the_token_closed() {
    let store = tempfile::tempdir().unwrap();
    let store = store.path();
    let broken = "chat_id = 42\ntoken = 123:abc\n";
    std::fs::write(store.join("telegram.toml"), broken).unwrap();
    let first = first_sealing(store, &[]);
    assert!(first.undone.is_empty(), "{:?}", first.undone);
    keep_standing(store, &first);
    let [closed] = KEPT.closed_in(store).try_into().expect("one entry");
    let text = closed.text();
    assert!(
        text.contains("the file telegram.toml does not read: "),
        "{text}"
    );
    assert!(!text.contains("123"), "{text}");
    assert_eq!(text_of(store, "telegram.toml"), broken);
    let record = text_of(store, "sealing.json");
    assert!(
        !record.contains("telegram-token"),
        "it waits for the next start"
    );
}

/// The old config is copied at a later start, with a plain token: until then its kind is not
/// sealed for good.
#[test]
fn the_telegram_token_waits_for_the_old_config() {
    let store = tempfile::tempdir().unwrap();
    let store = store.path();
    let host = Host {
        mechanisms: &[],
        delete_old_telegram_config: &|_| anyhow::bail!("no copy"),
        in_settings: &[token_in_settings()],
        add_passphrase: &no_old_key,
    };
    assert_eq!(run(store, &host, &mut || {}).undone.len(), 1);
    std::fs::write(store.join("telegram.toml"), BOT).unwrap();
    std::fs::write(store.join("events.toml"), EVENTS).unwrap();
    let result = seal(store, &mut || {});
    assert!(result.closed.is_empty(), "{:?}", result.closed);
    assert_eq!(text_of(store, "telegram.toml"), BOT_SETTINGS);
}
