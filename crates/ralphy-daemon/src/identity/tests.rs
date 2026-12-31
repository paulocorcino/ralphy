use super::*;

#[test]
fn mint_once_id_is_stable() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("daemon.toml");
    let first = baptize(&path, "anvil".into(), "🐙".into()).unwrap();
    let second = baptize(&path, "renamed".into(), "🐺".into()).unwrap();
    assert_eq!(first.id, second.id, "id must survive a re-baptism");
    assert_eq!(second.name, "renamed");
    assert_eq!(second.avatar, "🐺");
}

/// The id is read once the lock is held, so the identity that another writer
/// saved just before is not minted again.
#[test]
fn a_baptism_keeps_what_the_writer_before_it_saved() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("daemon.toml");
    let mut other = None;
    let wait_for_the_other_writer = |path: &Path| {
        other = Some(baptize(path, "forge".into(), "🐙".into())?);
        lock_table(path)
    };
    let kept = baptize_with(&path, wait_for_the_other_writer, |stored| {
        stored.expect("the identity of the other writer")
    });
    assert_eq!(kept.unwrap(), other.unwrap());
}

/// The first start of a daemon does not replace the name that the owner gave
/// at the same time.
#[test]
fn a_new_baptism_keeps_a_stored_identity() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("daemon.toml");
    let given = baptize(&path, "forge".into(), "🐙".into()).unwrap();
    let after = baptize_new(&path, "anvil".into(), "🐺".into()).unwrap();
    assert_eq!(after, given);
    assert_eq!(load_from(&path).unwrap(), Some(given));
}

#[test]
fn validate_name_table() {
    let longest = "a".repeat(NAME_MAX);
    let too_long = "a".repeat(NAME_MAX + 1);
    let rows: [(&str, std::result::Result<&str, NameError>); 13] = [
        ("run", Err(NameError::Reserved("run".into()))),
        ("queue", Err(NameError::Reserved("queue".into()))),
        ("forge", Err(NameError::Reserved("forge".into()))),
        ("anvil", Ok("anvil")),
        ("  Anvil ", Ok("anvil")),
        ("", Err(NameError::Empty)),
        ("has space", Err(NameError::InvalidChars)),
        ("paulo-wsl", Ok("paulo-wsl")),
        ("-anvil", Err(NameError::Hyphens)),
        ("anvil-", Err(NameError::Hyphens)),
        ("an--vil", Err(NameError::Hyphens)),
        (&longest, Ok(&longest)),
        (&too_long, Err(NameError::TooLong)),
    ];
    for (raw, want) in rows {
        let want = want.map(str::to_owned);
        assert_eq!(validate_name(raw), want, "{raw:?}");
    }
}

#[test]
fn suggest_name_strips_domain() {
    assert_eq!(suggest_name("MyBox.example.com"), "mybox");
    assert_eq!(suggest_name("run"), "ralphy", "reserved stem falls back");
    assert_eq!(suggest_name("...."), "ralphy", "empty stem falls back");
    assert_eq!(
        suggest_name("-My--Box-.lan"),
        "my-box",
        "hyphens are tidied"
    );
    let long = suggest_name(&"b".repeat(NAME_MAX + 9));
    assert_eq!(long, "b".repeat(NAME_MAX), "a long host is cut");
}

type Row<'a> = (
    &'a str,
    &'a str,
    Option<&'a str>,
    &'a [String],
    Option<&'a str>,
);

#[test]
fn default_name_table() {
    let taken = vec!["vps-ralphy1".to_owned(), "VPS-ralphy1-2".to_owned()];
    let host = "h".repeat(20);
    let user = "u".repeat(20);
    let cut = format!("{host}-{}", "u".repeat(NAME_MAX - 21));
    let cut_2 = format!("{host}-{}-2", "u".repeat(NAME_MAX - 23));
    let taken_cut = vec![cut.clone()];
    let rows: [Row<'_>; 9] = [
        (
            "joined",
            "vps.example.com",
            Some("Ralphy1"),
            &[],
            Some("vps-ralphy1"),
        ),
        ("no user", "vps", None, &[], Some("vps")),
        ("empty user", "vps", Some(""), &[], Some("vps")),
        (
            "taken",
            "vps",
            Some("ralphy1"),
            &taken,
            Some("vps-ralphy1-3"),
        ),
        ("reserved", "run", None, &[], Some("run-2")),
        ("empty host", "", Some("ralphy1"), &[], None),
        ("dots host", "...", Some("ralphy1"), &[], None),
        ("long", &host, Some(&user), &[], Some(&cut)),
        ("long taken", &host, Some(&user), &taken_cut, Some(&cut_2)),
    ];
    for (name, host, user, taken, want) in rows {
        let want = want.map(str::to_owned);
        assert_eq!(default_name(host, user, taken), want, "{name}");
    }
}

#[test]
fn avatar_by_number_is_one_indexed() {
    assert_eq!(avatar_by_number(1), Some(AVATARS[0]));
    assert_eq!(avatar_by_number(0), None);
    assert_eq!(avatar_by_number(AVATARS.len() + 1), None);
    assert_eq!(
        avatar_by_number(AVATARS.len()),
        Some(AVATARS[AVATARS.len() - 1])
    );
}

#[test]
fn identity_round_trips_to_disk() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("nested").join("daemon.toml");
    let original = baptize(&path, "anvil".into(), "🐙".into()).unwrap();
    let loaded = load_from(&path).unwrap().expect("just saved");
    assert_eq!(original, loaded);
}

/// A `daemon.toml` as a baptized daemon has it on disk. The id is kept for
/// life and names the daemon in the fleet, so a ulid update that changes how
/// it parses or prints fails here instead of renaming a peer (#443). The
/// u128 comes from a Crockford base32 decode in Python, not from the crate.
#[test]
fn a_daemon_toml_written_by_an_earlier_build_still_loads() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("daemon.toml");
    let stored = "id = \"01ARZ3NDEKTSV4RRFFQ69G5FAV\"\nname = \"anvil\"\navatar = \"🐙\"\n";
    std::fs::write(&path, stored).unwrap();

    let loaded = load_from(&path).unwrap().expect("a stored identity");
    assert_eq!(
        loaded.id.0,
        1_777_027_686_520_646_174_104_517_696_511_196_507
    );
    assert_eq!(loaded.id.timestamp_ms(), 1_469_922_850_259);
    assert_eq!(loaded.id.to_string(), "01ARZ3NDEKTSV4RRFFQ69G5FAV");

    let again = baptize(&path, "anvil".into(), "🐙".into()).unwrap();
    assert_eq!(again.id, loaded.id, "a re-baptism keeps the stored id");
    assert_eq!(std::fs::read_to_string(&path).unwrap(), stored);
}

#[test]
fn baptize_keeps_the_stored_port() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("daemon.toml");
    std::fs::write(
        &path,
        "port = 7261
",
    )
    .unwrap();
    baptize(&path, "anvil".into(), "🐙".into()).unwrap();
    let table = load_table(&path).unwrap().expect("a saved file");
    assert_eq!(
        table.get("port").and_then(toml::Value::as_integer),
        Some(7261)
    );
}

#[test]
fn a_daemon_toml_with_only_a_port_has_no_identity() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("daemon.toml");
    std::fs::write(
        &path,
        "port = 7261
",
    )
    .unwrap();
    assert_eq!(load_from(&path).unwrap(), None);
}

#[test]
fn load_from_missing_is_none() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("absent.toml");
    assert_eq!(load_from(&path).unwrap(), None);
}

#[test]
fn daemon_toml_path_under_global_store() {
    let dir = tempfile::tempdir().unwrap();
    let path = daemon_toml_path_for(None, Some(dir.path().into())).unwrap();
    assert_eq!(path, dir.path().join(".ralphy").join("daemon.toml"));
    let over = daemon_toml_path_for(Some("d".into()), Some(dir.path().into())).unwrap();
    assert_eq!(over, Path::new("d").join("daemon.toml"));
    assert!(daemon_toml_path_for(None, None).is_err());
}
