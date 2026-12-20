use super::*;

/// The Claude arguments after the conversation id that every launch starts with.
pub(super) fn after_conversation(spec: &SessionSpec) -> &[OsString] {
    let id = spec
        .conversation
        .as_ref()
        .map(|c| c.id.as_str())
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
    let id = first.conversation.as_ref().map_or("", |c| c.id.as_str());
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

/// To continue, the launch names the kept conversation in place of a new one
/// and keeps every other flag; a launch with no conversation stays as it is.
#[test]
fn a_continued_launch_resumes_the_conversation_and_keeps_its_other_flags() {
    let d = tempfile::tempdir().unwrap();
    let repo = opted_in_repo(&d);
    let mut spec = spec_for(Agent::Claude, &repo, repo.clone(), "o/r", (24, 80));
    let others = after_conversation(&spec).to_vec();
    continue_conversation(&mut spec, "c1".to_owned());
    assert_eq!(
        spec.args[..2],
        [OsString::from("--resume"), OsString::from("c1")]
    );
    assert_eq!(spec.args[2..], others[..]);
    let continued = LaunchConversation {
        id: "c1".to_owned(),
        continued: true,
    };
    assert_eq!(spec.conversation, Some(continued));

    let mut codex = spec_for(Agent::Codex, &repo, repo.clone(), "o/r", (24, 80));
    let before = codex.args.clone();
    continue_conversation(&mut codex, "c1".to_owned());
    assert_eq!((codex.args, codex.conversation), (before, None));
}
