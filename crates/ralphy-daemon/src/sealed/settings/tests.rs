use super::*;
use crate::sealed::first_sealing;
use crate::telegram_state::token_in_settings;

const BOT: &str = "token = \"123:abc\"\n";

fn open(store: &Path, settings: &str) -> Result<Option<String>, SealedError> {
    token_in_settings().open(store, settings, |token| Some(token.to_owned()))
}

/// `ralphy run` can start before the first daemon of this version.
#[test]
fn a_token_in_the_settings_counts_until_the_first_sealing() {
    let store = tempfile::tempdir().unwrap();
    let store = store.path();
    assert_eq!(open(store, BOT).unwrap().as_deref(), Some("123:abc"));
    assert_eq!(open(store, "").unwrap(), None);
    first_sealing(store, &[]);
    let error = open(store, BOT).unwrap_err();
    assert!(matches!(error.reason, Reason::LeftInSettings(_)), "{error}");
    assert_eq!(open(store, "").unwrap(), None);
}

/// The new value wins in no silent way over one that an older version wrote after it.
#[test]
fn another_value_in_the_settings_is_an_error() {
    let store = tempfile::tempdir().unwrap();
    let store = store.path();
    crate::sealed::seal_owner_only(store, &Secret::TelegramToken, b"123:abc").unwrap();
    assert_eq!(open(store, BOT).unwrap().as_deref(), Some("123:abc"));
    let error = open(store, "token = \"456:def\"\n").unwrap_err();
    assert!(matches!(error.reason, Reason::LeftInSettings(_)), "{error}");
}

#[test]
fn a_save_with_nothing_deletes_both_files() {
    let store = tempfile::tempdir().unwrap();
    let settings = store.path().join("telegram.toml");
    let place = token_in_settings();
    let secret = place.secret.path_in(store.path());
    place
        .save(&settings, Some(b"123:abc"), Some("chat_id = 1\n"))
        .unwrap();
    assert_eq!(std::fs::read(&secret).unwrap(), b"123:abc");
    assert_eq!(std::fs::read(&settings).unwrap(), b"chat_id = 1\n");
    for _ in 0..2 {
        place.save(&settings, None, None).unwrap();
        assert!(!secret.exists() && !settings.exists());
    }
}

#[test]
fn a_value_is_replaced_only_when_the_store_has_the_known_one() {
    let store = tempfile::tempdir().unwrap();
    let settings = store.path().join("telegram.toml");
    let place = token_in_settings();
    let is_known = |settings: &str, value: &str| settings.contains("chat_id = 1") && value == "a";
    let replace = || place.replace(&settings, b"b", is_known).unwrap();
    assert!(!replace() && !settings.exists(), "there is none");

    // An older version kept the value in the settings.
    std::fs::write(&settings, "token = \"a\"\nchat_id = 1\n").unwrap();
    assert!(replace());
    let left = std::fs::read_to_string(&settings).unwrap();
    assert_eq!(left, "chat_id = 1\n");
    assert_eq!(open(store.path(), &left).unwrap().as_deref(), Some("b"));
    assert!(!replace(), "it has another value now");
}
