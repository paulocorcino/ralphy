use super::*;
use crate::doctor::{evaluate, MachineFacts};

fn lines(level: LevelRead, closed: &[&str]) -> Vec<ToolLine> {
    let facts = MachineFacts {
        sealing: Some(SealingFacts {
            level,
            closed: closed.iter().map(|text| (*text).to_owned()).collect(),
            plain: None,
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
