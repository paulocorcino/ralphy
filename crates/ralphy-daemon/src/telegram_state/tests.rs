use super::*;
use std::time::Duration;

fn at(secs: u64) -> SystemTime {
    SystemTime::UNIX_EPOCH + Duration::from_secs(1_800_000_000 + secs)
}

#[test]
fn a_claim_expires_after_three_minutes() {
    let dir = tempfile::tempdir().expect("a temp dir");
    let with_bot = dir.path().join("telegram.toml");
    std::fs::write(
        &with_bot,
        "token = \"123:abc\"
chat_id = 42
",
    )
    .expect("write the config");
    let no_config = dir.path().join("none.toml");
    let through = TelegramState::ThroughMain {
        main: "m".to_owned(),
    };
    // (case, config, seconds since the claim, state)
    let rows = [
        ("2 min 59 s, a config", &with_bot, 179, through),
        ("3 min 1 s, a config", &with_bot, 181, TelegramState::Sends),
        (
            "3 min 1 s, no config",
            &no_config,
            181,
            TelegramState::off(OffReason::NotSetUp),
        ),
    ];
    for (case, config, age, want) in rows {
        let claim = SharedClaim::default();
        claim
            .lock()
            .expect("the claim lock")
            .take("m".to_owned(), at(0));
        assert_eq!(state_with(config, &claim, at(age)), want, "{case}");
    }
}

#[test]
fn off_says_why() {
    let dir = tempfile::tempdir().expect("a temp dir");
    let config = dir.path().join("telegram.toml");
    let write = |text: &str| std::fs::write(&config, text).expect("write the config");
    let off = TelegramState::off;
    assert_eq!(state_at(&config), off(OffReason::NotSetUp), "no file");
    write("token = \"123:abc\"\n");
    assert_eq!(state_at(&config), off(OffReason::NoChat), "no chat");
    write("token = \" \"\nchat_id = 42\n");
    assert_eq!(state_at(&config), off(OffReason::NotSetUp), "a blank token");
    write("token = \"123:abc\"\nchat_id = \"not a number\"\n");
    assert_eq!(
        state_at(&config),
        off(OffReason::Unreadable),
        "a broken file"
    );
    assert_eq!(state_at(Path::new("")), off(OffReason::NoStore), "no store");
    write("token = \"123:abc\"\nchat_id = 42\n");
    assert_eq!(state_at(&config), TelegramState::Sends);
}

#[test]
fn a_state_is_logged_once_and_again_when_it_changes() {
    let mut log = StateLog::default();
    let config = Path::new("telegram.toml");
    assert!(
        log.note(TelegramState::off(OffReason::NotSetUp), config),
        "the first"
    );
    assert!(
        !log.note(TelegramState::off(OffReason::NotSetUp), config),
        "the same"
    );
    assert!(
        log.note(TelegramState::off(OffReason::NoChat), config),
        "a new reason"
    );
    assert!(log.note(TelegramState::Sends, config), "a change");
    assert!(!log.note(TelegramState::Sends, config));
}

/// `ralphy doctor` reads the joined reply the route writes.
#[test]
fn the_fleet_reply_reads_back() {
    let peer = |id: &str| PeerName {
        daemon_id: id.to_owned(),
        name: format!("name-{id}"),
        environment: "WSL: Ubuntu".to_owned(),
    };
    let fleet = FleetTelegram {
        state: TelegramState::Sends,
        main_name: None,
        peers: vec![PeerTelegram {
            peer: peer("a"),
            state: TelegramState::ThroughMain {
                main: "m".to_owned(),
            },
            main_name: Some("main".to_owned()),
        }],
        unanswered: vec![peer("b")],
    };
    let json = serde_json::to_value(&fleet).expect("JSON");
    assert_eq!(json["peers"][0]["state"], "through-main", "{json}");
    assert_eq!(json["peers"][0]["daemon_id"], "a", "{json}");
    assert_eq!(json["unanswered"][0]["name"], "name-b", "{json}");
    let back: FleetTelegram = serde_json::from_value(json).expect("read back");
    assert_eq!(back, fleet);
    let alone: FleetTelegram =
        serde_json::from_str(r#"{"state":"off","why":"no-chat"}"#).expect("one daemon");
    assert_eq!(
        alone,
        FleetTelegram::alone(TelegramState::off(OffReason::NoChat))
    );
}

/// An older daemon says `{"state":"off"}` and an older main reads the new
/// reply: neither breaks the other.
#[test]
fn an_older_daemons_off_still_parses() {
    let older: TelegramState = serde_json::from_str(r#"{"state":"off"}"#).expect("an older reply");
    assert_eq!(older, TelegramState::Off { why: None });
    assert_eq!(older.text(), "off");
    let newer = serde_json::to_value(TelegramState::off(OffReason::NoChat)).expect("JSON");
    assert_eq!(
        newer,
        serde_json::json!({ "state": "off", "why": "no-chat" })
    );
    let unknown = serde_json::to_value(TelegramState::Off { why: None }).expect("JSON");
    assert_eq!(
        unknown,
        serde_json::json!({ "state": "off" }),
        "no `why: null`"
    );
}

/// The token of the environment wins, so a stored one that does not open is not in its way.
#[test]
fn a_given_token_leaves_the_stored_one_closed() {
    let dir = tempfile::tempdir().expect("a temp dir");
    let config = dir.path().join("telegram.toml");
    std::fs::write(&config, "chat_id = 42\n").expect("write the config");
    let token = crate::sealed::Secret::TelegramToken.path_in(dir.path());
    std::fs::write(token, b"RALPHY-SEALED 1\n").expect("a damaged token");
    let error = config_at(&config, None).expect_err("it does not open");
    assert!(error.to_string().contains("Telegram bot token"), "{error}");
    assert_eq!(
        state_at(&config),
        TelegramState::off(OffReason::Unreadable),
        "it is not \"no bot is set up\""
    );
    let given = config_at(&config, Some("env".to_owned())).expect("a config");
    assert_eq!(
        given.map(|c| (c.token, c.chat_id)),
        Some(("env".to_owned(), Some(42)))
    );
}
