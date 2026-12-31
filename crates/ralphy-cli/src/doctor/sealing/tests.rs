use super::*;
use crate::doctor::{evaluate, MachineFacts};

fn lines(level: LevelRead, closed: &[&str]) -> Vec<ToolLine> {
    let facts = MachineFacts {
        sealing: Some(SealingFacts {
            level,
            closed: closed.iter().map(|text| (*text).to_owned()).collect(),
            plain: None,
            old_key_hosts: Vec::new(),
        }),
        ..MachineFacts::default()
    };
    evaluate(&facts, false)
        .tools
        .into_iter()
        .filter(|line| line.tool == Tool::Sealing)
        .collect()
}

#[test]
fn doctor_names_the_level_and_the_closed_secret() {
    let closed = "The daemon token does not open: the store key is missing. Delete its file.";
    let found = lines(LevelRead::Level(ProtectionLevel::System), &[closed]);
    let [level, secret] = found.as_slice() else {
        panic!("one level line and one secret line: {found:?}");
    };
    assert!(level.ok);
    assert!(
        level.text.starts_with("Protected by the system: "),
        "{}",
        level.text
    );
    assert!(
        level.text.contains("does not open for another account"),
        "{}",
        level.text
    );
    assert!(
        !secret.ok && !secret.required,
        "a warning, never a missing tool"
    );
    assert_eq!(secret.text, closed);
}

#[test]
fn each_level_has_its_words() {
    let words = |level| lines(LevelRead::Level(level), &[])[0].text.clone();
    assert!(words(ProtectionLevel::ThisMachine).starts_with("Tied to this computer: "));
    let owner_only = lines(LevelRead::Level(ProtectionLevel::OwnerOnly), &[]);
    assert!(owner_only[0]
        .text
        .starts_with("Not protected: a copy opens anywhere: "));
    assert!(!owner_only[0].ok, "the weak level is a warning");
}

#[test]
fn a_store_with_no_store_key_or_an_unreadable_one_is_said() {
    let none = lines(LevelRead::NoStoreKey, &[]);
    assert!(none[0].ok && none[0].text.starts_with("not sealed yet"));
    let bad = lines(LevelRead::Unreadable("damaged".to_owned()), &[]);
    assert!(!bad[0].ok);
    assert_eq!(bad[0].text, "the store key cannot be read: damaged");
}

/// One host waits that the record does not know yet, and one was forgotten. The third has the
/// new line: it waits only once the new key is in use. No daemon runs.
#[test]
fn doctor_names_the_hosts_with_an_old_key() {
    let root = tempfile::tempdir().unwrap();
    let store = root.path();
    assert_eq!(old_key_hosts(store), Vec::<String>::new());
    let peer = |id: &str, name: &str| {
        let text = format!(
            "daemon_id = \"{id}\"\nname = \"{name}\"\navatar = \"\"\naddress = \"127.0.0.1\"\n\
             port = 7402\nenvironment = \"Linux\"\ntoken = \"t\"\nprotocol_version = {}\n\
             [tunnel]\ndestination = \"{name}\"\npeer_port = 7257\nlocal_port = 7402\n\
             uses_peer_key = true\n",
            ralphy_daemon::peer::PEER_PROTOCOL_VERSION
        );
        std::fs::create_dir_all(store.join("peers")).unwrap();
        std::fs::write(store.join("peers").join(format!("{id}.toml")), text).unwrap();
    };
    peer("01ARZ3NDEKTSV4RRFFQ69G5FA0", "anvil");
    peer("01ARZ3NDEKTSV4RRFFQ69G5FC0", "forge");
    let mac = r#"[{"id":"01ARZ3NDEKTSV4RRFFQ69G5FD0","name":"mac"}]"#;
    let now = std::time::UNIX_EPOCH.elapsed().unwrap().as_secs();
    let record = format!(
        r#"{{"version":1,"new":"0011223344556677","hosts":{{"01ARZ3NDEKTSV4RRFFQ69G5FA0":
        {{"name":"a","proven":{now},"old_line_removed":false}}}},"old_bodies":[
        {{"body":"AAAA","hosts":{mac}}},{{"body":"BBBB","hosts":{mac}}}]}}"#
    );
    std::fs::create_dir(store.join("ssh")).unwrap();
    let file = store.join("ssh").join("peer-key-replacement.json");
    std::fs::write(&file, &record).unwrap();

    let facts = |hosts| MachineFacts {
        sealing: Some(SealingFacts {
            level: LevelRead::Level(ProtectionLevel::System),
            closed: Vec::new(),
            plain: None,
            old_key_hosts: hosts,
        }),
        ..MachineFacts::default()
    };
    let found = evaluate(&facts(old_key_hosts(store)), false).tools;
    let found: Vec<_> = found
        .iter()
        .filter(|line| line.name == "host with an old SSH key")
        .collect();
    let [forge, mac] = found.as_slice() else {
        panic!("one line for each host: {found:?}");
    };
    assert!(forge.text.starts_with("forge still accepts"), "{forge:?}");
    assert!(mac.text.starts_with("mac was removed"), "{mac:?}");
    assert!(!mac.ok && !mac.required, "a warning, never a missing tool");
    assert_eq!(std::fs::read_to_string(&file).unwrap(), record);

    let pointer = r#"{"version":1,"current":"0011223344556677"}"#;
    std::fs::write(store.join("ssh").join("peer-key.json"), pointer).unwrap();
    let after = old_key_hosts(store);
    assert!(after[0].starts_with("anvil still accepts"), "{after:?}");
    assert_eq!(
        after.len(),
        2,
        "forge was added with the new key: {after:?}"
    );

    let keys = r#""damaged":{"copy":"/home/me/.ssh/good","whole":["",""]},"proven"#;
    std::fs::write(&file, record.replace(r#""proven"#, keys)).unwrap();
    let damaged = &old_key_hosts(store)[0];
    assert!(
        damaged.contains("The file /home/me/.ssh/good on anvil has the whole text"),
        "{damaged}"
    );
    std::fs::write(&file, &record).unwrap();

    // Its host can need the old key, so the replacement does not end.
    std::fs::write(store.join("peers").join("broken.toml"), "not TOML [").unwrap();
    let unread = old_key_hosts(store).pop().expect("a line");
    assert!(unread.contains("cannot read broken.toml"), "{unread}");

    std::fs::write(&file, "not JSON").unwrap();
    let damaged = old_key_hosts(store).concat();
    assert!(damaged.contains("peer-key-replacement.json"), "{damaged}");
}

#[test]
fn a_running_daemon_with_a_closed_login_is_named() {
    let answered = |status| closed_in(Err(Answered(status).into()));
    assert_eq!(answered(503), [LOGIN_CLOSED]);
    assert_eq!(answered(404), [""; 0]);
}
