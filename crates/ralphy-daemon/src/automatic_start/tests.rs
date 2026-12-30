use super::*;
use crate::desk::{DeskRecord, DeskStore};
use crate::session::SessionManager;

const ME: &str = "01ARZ3NDEKTSV4RRFFQ69G5FAV";
const OTHER: &str = "01ARZ3NDEKTSV4RRFFQ69G5FAZ";

fn window(id: &str, daemon_id: Option<&str>) -> DeskRecord {
    DeskRecord {
        id: id.to_owned(),
        daemon_id: daemon_id.map(str::to_owned),
        kind: "agent".to_owned(),
        always_on: true,
        ..DeskRecord::default()
    }
}

#[test]
fn no_console_of_this_store_starts_by_itself_and_each_keeps_its_conversation() {
    let dir = tempfile::tempdir().expect("a store");
    let store = dir.path();
    let console = |record: &str, more: serde_json::Value| {
        let mut entry = serde_json::json!({
            "record": record, "session": 1, "repo": "owner/r", "agent": "claude",
            "kind": "agent", "checkout": null, "environment": null, "root": null,
            "screen": false, "ended": false,
            "conversation": { "id": "talk", "can_continue": true },
        });
        let fields = entry.as_object_mut().expect("an object");
        fields.extend(more.as_object().expect("an object").clone());
        entry
    };
    let consoles = [
        console("active", serde_json::json!({})),
        console(
            "cut",
            serde_json::json!({ "ended": true, "to_start": true }),
        ),
        console(
            "theirs",
            serde_json::json!({ "desk": OTHER, "always_on_by": [OTHER] }),
        ),
    ];
    std::fs::create_dir(store.join("consoles")).expect("the consoles folder");
    let file = serde_json::json!({ "version": 1, "consoles": consoles });
    std::fs::write(store.join("consoles/custody.json"), file.to_string()).expect("the record");
    let toml = format!("id = \"{ME}\"\nname = \"lab\"\navatar = \"x\"\n");
    std::fs::write(store.join("daemon.toml"), toml).expect("the identity");
    let windows = vec![
        window("own", None),
        window("mine", Some(ME)),
        window("far", Some(OTHER)),
    ];
    let kept = DeskStore {
        windows,
        ..DeskStore::default()
    };
    desk::save_to(&kept, &store.join("desk.toml")).expect("the desk");

    turn_off_every_console(store).expect("turned off");

    let next = SessionManager::continuing(store.join("daemon-session-id"));
    assert!(next.records_to_start().is_empty());
    assert!(next.to_start_for_other_desks().is_empty());
    for record in ["active", "cut", "theirs"] {
        let talk = next.conversation_to_continue(record, None);
        assert_eq!(talk.as_deref(), Some("talk"), "{record}");
    }
    let kept = desk::load_from(&store.join("desk.toml")).expect("the desk");
    let on: Vec<_> = kept.windows.iter().filter(|w| w.always_on).collect();
    let on: Vec<_> = on.iter().map(|w| w.id.as_str()).collect();
    assert_eq!(on, ["far"], "a console of another host is not changed");
}

#[test]
fn a_store_with_no_console_is_left_without_one() {
    let dir = tempfile::tempdir().expect("a store");
    turn_off_every_console(dir.path()).expect("nothing to turn off");
    assert!(!dir.path().join("consoles").exists());
}
