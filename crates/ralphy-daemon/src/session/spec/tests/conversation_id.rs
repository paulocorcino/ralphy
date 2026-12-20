use super::*;

/// The Claude arguments after the conversation id that every launch starts with.
pub(super) fn after_conversation(spec: &SessionSpec) -> &[OsString] {
    let id = spec
        .conversation
        .as_deref()
        .expect("a Claude launch has a conversation id");
    assert_eq!(
        spec.args[..2],
        [OsString::from("--session-id"), OsString::from(id)]
    );
    &spec.args[2..]
}

/// Each Claude launch gives the vendor a new conversation id, and the spec
/// carries the same id so the custody record can keep it (ADR-0083 D22).
#[test]
fn a_claude_launch_gives_the_vendor_a_new_conversation_id() {
    let d = tempfile::tempdir().unwrap();
    let launch = || spec_for(Agent::Claude, d.path(), d.path().into(), "o/r", (24, 80));
    let (first, second) = (launch(), launch());
    after_conversation(&first);
    let id = first.conversation.as_deref().unwrap_or_default();
    assert!(uuid::Uuid::parse_str(id).is_ok(), "not a UUID: {id}");
    assert_ne!(first.conversation, second.conversation);

    for agent in Agent::ALL.iter().filter(|a| **a != Agent::Claude) {
        let other = spec_for(*agent, d.path(), d.path().into(), "o/r", (24, 80));
        assert_eq!(other.conversation, None, "{agent:?}");
        assert!(
            !other.args.contains(&OsString::from("--session-id")),
            "{agent:?}"
        );
    }
}
